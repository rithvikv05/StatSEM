//! Subscription licensing for the desktop app.
//!
//! The license server issues short-lived signed licenses (see
//! backend-rust/src/license_token.rs). This module:
//! - signs the user in through the browser (auth.rs),
//! - re-checks with the server every few hours and on wake from sleep,
//! - checks the license's expiry locally every minute, so the app locks on
//!   time even when it stays open and offline,
//! - tells the frontend (`subscription://changed` event) and the engine
//!   (`LICENSE` lines on its stdin) whenever the state changes.

pub mod api;
mod auth;
pub mod config;
mod device;
mod state;
mod store;

use crate::license_token::{self, unix_now, LicenseClaims};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use config::{dev_bypass, OFFLINE_RETRY_INTERVAL, SLEEP_DETECT_SECONDS, TICK, WEB_URL};
pub use state::SubscriptionState;
use state::{evaluate, Inputs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use store::{Saved, Store, Verdict};
use tauri::{AppHandle, Emitter, Manager as _};

pub const CHANGED_EVENT: &str = "subscription://changed";

/// URL-safe random string with `bytes` bytes of OS entropy.
pub(crate) fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    getrandom::getrandom(&mut buffer).expect("operating system random number generator unavailable");
    URL_SAFE_NO_PAD.encode(buffer)
}

struct Inner {
    saved: Saved,
    /// Verified claims of `saved.license`.
    claims: Option<LicenseClaims>,
    refresh_token: Option<String>,
    /// The latest server check failed.
    offline: bool,
    /// Shown instead of the sign-in screen while signed out (errors, device limit, signing in).
    notice: Option<SubscriptionState>,
    last_check: Option<Instant>,
    persisted_last_seen: u64,
    published: Option<SubscriptionState>,
    /// The license last sent to the engine (`None` = locked).
    engine_license: Option<Option<String>>,
}

struct Monitor {
    app: AppHandle,
    store: Store,
    fingerprint: String,
    inner: Mutex<Inner>,
    /// Serializes server checks (timer vs "Check again").
    check_lock: Mutex<()>,
    wake: (Mutex<bool>, Condvar),
    sign_in_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

static MONITOR: OnceLock<Monitor> = OnceLock::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn verify_for_device(token: &str, fingerprint: &str) -> Result<LicenseClaims, String> {
    let claims = license_token::verify(token)?;
    if claims.fp != fingerprint {
        return Err("License was issued to another computer".into());
    }
    Ok(claims)
}

/// Starts licensing. Call after the engine is running.
pub fn init(app: &AppHandle) -> Result<(), String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let store = Store::new(data_dir.clone());
    let fingerprint = device::fingerprint(&data_dir);
    let saved = store.load();
    let claims = saved
        .license
        .as_deref()
        .and_then(|token| verify_for_device(token, &fingerprint).ok());
    let refresh_token = if dev_bypass() { None } else { store::load_refresh_token() };
    let persisted_last_seen = saved.last_seen;

    let monitor = Monitor {
        app: app.clone(),
        store,
        fingerprint,
        inner: Mutex::new(Inner {
            saved,
            claims,
            refresh_token,
            offline: false,
            notice: None,
            last_check: None,
            persisted_last_seen,
            published: None,
            engine_license: None,
        }),
        check_lock: Mutex::new(()),
        wake: (Mutex::new(false), Condvar::new()),
        sign_in_cancel: Mutex::new(None),
    };
    MONITOR.set(monitor).map_err(|_| "Subscription monitor already started".to_string())?;
    let monitor = MONITOR.get().expect("just set");
    monitor.publish(&mut lock(&monitor.inner));
    if dev_bypass() {
        log::warn!("STATSEM_LICENSE_DISABLED=1: subscription checks are off (development only)");
        return Ok(());
    }
    std::thread::Builder::new()
        .name("subscription-monitor".into())
        .spawn(|| MONITOR.get().expect("started").run())
        .map_err(|e| e.to_string())?;
    Ok(())
}

impl Monitor {
    fn state_of(&self, inner: &Inner) -> SubscriptionState {
        if dev_bypass() {
            return SubscriptionState::Active {
                email: "developer".into(),
                plan: "developer".into(),
                status: "active".into(),
                entitled_until: u64::from(u32::MAX),
                paid_until: u64::from(u32::MAX),
                valid_until: u64::from(u32::MAX),
                cancel_at_period_end: false,
                offline: false,
            };
        }
        if inner.refresh_token.is_none() {
            return inner.notice.clone().unwrap_or(SubscriptionState::SignedOut { error: None });
        }
        evaluate(&Inputs {
            signed_in: true,
            license: inner.claims.as_ref(),
            verdict: inner.saved.verdict.as_ref(),
            now: unix_now(),
            last_seen: inner.saved.last_seen,
            offline: inner.offline,
        })
    }

    /// Notifies the frontend and the engine if anything changed.
    fn publish(&self, inner: &mut Inner) {
        let state = self.state_of(inner);
        let engine_license = state.unlocked().then(|| inner.saved.license.clone()).flatten();
        if inner.engine_license.as_ref() != Some(&engine_license) {
            let line = format!("LICENSE {}", engine_license.as_deref().unwrap_or("-"));
            if crate::backend_runner::send_engine_line(&line).is_ok() {
                inner.engine_license = Some(engine_license);
            }
        }
        if inner.published.as_ref() != Some(&state) {
            log::info!("Subscription state: {}", serde_json::to_value(&state).map(|v| v["state"].to_string()).unwrap_or_default());
            let _ = self.app.emit(CHANGED_EVENT, &state);
            inner.published = Some(state);
        }
    }

    fn persist(&self, inner: &mut Inner) {
        self.store.save(&inner.saved);
        inner.persisted_last_seen = inner.saved.last_seen;
    }

    fn wake(&self) {
        let (flag, condvar) = &self.wake;
        *lock(flag) = true;
        condvar.notify_all();
    }

    /// Background loop: local expiry every TICK, server checks when due.
    fn run(&self) {
        let mut last_wall = unix_now();
        let mut last_mono = Instant::now();
        loop {
            let now = unix_now();
            let mono = Instant::now();
            // Wall clock ran ahead of the monotonic clock: the computer slept.
            let mono_elapsed = mono.duration_since(last_mono).as_secs();
            let slept = now.saturating_sub(last_wall) > mono_elapsed + SLEEP_DETECT_SECONDS;
            last_wall = now;
            last_mono = mono;

            let due = {
                let mut inner = lock(&self.inner);
                // `last_seen` advances with real elapsed time even if the wall
                // clock is frozen or set back, so the license still runs out
                // (and a clock far behind it requires an online check).
                let seen = now.max(inner.saved.last_seen.saturating_add(mono_elapsed));
                if seen > inner.saved.last_seen {
                    inner.saved.last_seen = seen;
                    if seen >= inner.persisted_last_seen + 600 {
                        self.persist(&mut inner);
                    }
                }
                self.publish(&mut inner);
                let interval = match inner.published.as_ref() {
                    Some(SubscriptionState::Active { offline: false, .. }) => Some(config::recheck_interval()),
                    Some(SubscriptionState::Active { offline: true, .. }) | Some(SubscriptionState::Expired { .. }) => {
                        Some(OFFLINE_RETRY_INTERVAL)
                    }
                    Some(SubscriptionState::VerificationRequired { .. }) => Some(TICK),
                    Some(SubscriptionState::Loading) => Some(Duration::ZERO),
                    _ => None, // signed out: nothing to check
                };
                interval.is_some_and(|interval| {
                    slept || inner.last_check.map_or(true, |at| at.elapsed() >= interval)
                })
            };
            if due {
                self.check_now();
            }

            let (flag, condvar) = &self.wake;
            let woken = lock(flag);
            let (mut woken, _) = condvar
                .wait_timeout_while(woken, TICK, |woken| !*woken)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *woken = false;
        }
    }

    /// Asks the server now. Network I/O happens without holding the state lock.
    fn check_now(&self) {
        let _serial = lock(&self.check_lock);
        let Some(token) = lock(&self.inner).refresh_token.clone() else { return };
        let result = api::check(&token, &self.fingerprint);
        let mut inner = lock(&self.inner);
        inner.last_check = Some(Instant::now());
        if inner.refresh_token.as_deref() != Some(token.as_str()) {
            return; // signed out or in again meanwhile
        }
        match result {
            Ok(reply) => self.apply_reply(&mut inner, reply),
            Err(error) => {
                log::warn!("Subscription check failed: {error}");
                inner.offline = true;
            }
        }
        self.publish(&mut inner);
    }

    fn apply_reply(&self, inner: &mut Inner, reply: api::LicenseReply) {
        let now = unix_now();
        match reply.status.as_str() {
            "ok" => match reply.license.as_deref().map(|t| verify_for_device(t, &self.fingerprint)) {
                Some(Ok(claims)) => {
                    inner.saved.license = reply.license;
                    inner.saved.verdict = None;
                    inner.saved.last_seen = now;
                    inner.claims = Some(claims);
                    inner.offline = false;
                    self.persist(inner);
                }
                other => {
                    log::error!("Server returned an unusable license: {:?}", other.map(|r| r.err()));
                    inner.offline = true;
                }
            },
            "expired" | "no_subscription" | "trial_used" => {
                inner.saved.license = None;
                inner.saved.verdict = Some(Verdict {
                    reason: reply.status.clone(),
                    plan: reply.plan,
                    ended_at: reply.ended_at,
                    email: reply.email,
                });
                inner.saved.last_seen = now;
                inner.claims = None;
                inner.offline = false;
                self.persist(inner);
            }
            "device_revoked" => {
                self.forget_sign_in(inner);
                inner.notice = Some(SubscriptionState::DeviceRevoked);
            }
            "device_limit" => {
                inner.notice = Some(SubscriptionState::DeviceLimit {
                    devices: reply.devices.unwrap_or_default(),
                    max_devices: reply.max_devices.unwrap_or(2),
                });
            }
            other => {
                log::error!("Unexpected license server reply: {other}");
                inner.offline = true;
            }
        }
    }

    fn forget_sign_in(&self, inner: &mut Inner) {
        store::clear_refresh_token();
        inner.refresh_token = None;
        inner.claims = None;
        inner.offline = false;
        inner.last_check = None;
        inner.saved = Saved { last_seen: inner.saved.last_seen, ..Saved::default() };
        self.persist(inner);
    }

    fn sign_in(&self) {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut current = lock(&self.sign_in_cancel);
            if current.is_some() {
                return; // already in progress
            }
            *current = Some(Arc::clone(&cancel));
        }
        {
            let mut inner = lock(&self.inner);
            inner.notice = Some(SubscriptionState::SigningIn);
            self.publish(&mut inner);
        }

        let result = auth::sign_in(&self.fingerprint, &cancel);
        *lock(&self.sign_in_cancel) = None;

        let mut inner = lock(&self.inner);
        inner.notice = None;
        match result {
            Ok(mut reply) => match reply.refresh_token.take() {
                Some(token) => match store::save_refresh_token(&token) {
                    Ok(()) => {
                        inner.refresh_token = Some(token);
                        inner.last_check = Some(Instant::now());
                        self.apply_reply(&mut inner, reply);
                    }
                    Err(error) => {
                        log::warn!("Sign-in failed: {error}");
                        inner.notice = Some(SubscriptionState::SignedOut { error: Some(error) });
                    }
                },
                // device_limit: no slot, so no token.
                None => self.apply_reply(&mut inner, reply),
            },
            Err(error) if error == auth::CANCELLED => log::info!("Sign-in cancelled"),
            Err(error) => {
                log::warn!("Sign-in failed: {error}");
                inner.notice = Some(SubscriptionState::SignedOut { error: Some(error) });
            }
        }
        self.publish(&mut inner);
        drop(inner);
        if let Some(window) = self.app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        self.wake();
    }

    fn sign_out(&self) {
        if let Some(cancel) = lock(&self.sign_in_cancel).as_ref() {
            cancel.store(true, Ordering::SeqCst);
        }
        let token = {
            let mut inner = lock(&self.inner);
            let token = inner.refresh_token.clone();
            self.forget_sign_in(&mut inner);
            inner.notice = None;
            self.publish(&mut inner);
            token
        };
        // Free the device slot; failure (offline) just leaves the slot until revoked on the website.
        if let Some(token) = token {
            std::thread::spawn(move || {
                if let Err(error) = api::sign_out(&token) {
                    log::warn!("Could not release this device on the server: {error}");
                }
            });
        }
    }
}

fn monitor() -> Result<&'static Monitor, String> {
    MONITOR.get().ok_or_else(|| "Subscription service is not running".into())
}

// ─── Tauri commands ─────────────────────────────────────────────────────

#[tauri::command]
pub fn subscription_status() -> Result<SubscriptionState, String> {
    let monitor = monitor()?;
    let inner = lock(&monitor.inner);
    Ok(monitor.state_of(&inner))
}

#[tauri::command]
pub async fn subscription_sign_in() -> Result<SubscriptionState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let monitor = monitor()?;
        monitor.sign_in();
        let inner = lock(&monitor.inner);
        Ok(monitor.state_of(&inner))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn subscription_cancel_sign_in() -> Result<(), String> {
    if let Some(cancel) = lock(&monitor()?.sign_in_cancel).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// "Check again": asks the server immediately.
#[tauri::command]
pub async fn subscription_refresh() -> Result<SubscriptionState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let monitor = monitor()?;
        if !dev_bypass() {
            monitor.check_now();
        }
        let inner = lock(&monitor.inner);
        Ok(monitor.state_of(&inner))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn subscription_sign_out() -> Result<SubscriptionState, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let monitor = monitor()?;
        monitor.sign_out();
        let inner = lock(&monitor.inner);
        Ok(monitor.state_of(&inner))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens a website page: "pricing", "account" or "signup".
#[tauri::command]
pub fn subscription_open_page(page: String) -> Result<(), String> {
    let path = match page.as_str() {
        "pricing" => "/pricing",
        "account" => "/account",
        "signup" => "/signup",
        _ => return Err("Unknown page".into()),
    };
    crate::external_url::open_external(&format!("{}{path}", WEB_URL.trim_end_matches('/')))
}
