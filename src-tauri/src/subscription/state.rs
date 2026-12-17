//! What the app should show, decided from the license, the server's last
//! verdict and the clock. Pure, so every rule is unit-tested.

use super::api::DeviceInfo;
use super::config::CLOCK_ROLLBACK_TOLERANCE_SECONDS;
use super::store::Verdict;
use crate::license_token::{LicenseClaims, CLOCK_SKEW_SECONDS};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SubscriptionState {
    /// First check still running.
    Loading,
    SignedOut { error: Option<String> },
    SigningIn,
    /// The app is usable.
    Active {
        email: String,
        /// trial | monthly | yearly | developer
        plan: String,
        /// trialing | active | past_due | cancelled
        status: String,
        entitled_until: u64,
        /// End of the paid period: shown as the renewal date.
        paid_until: u64,
        valid_until: u64,
        cancel_at_period_end: bool,
        /// The last server check failed; running on the offline grace period.
        offline: bool,
    },
    /// Locked: the server says the trial/subscription has ended.
    Expired {
        email: Option<String>,
        plan: Option<String>,
        ended_at: Option<u64>,
        /// expired | no_subscription
        reason: String,
    },
    /// Locked until the server can be reached: offline too long, or the clock was set back.
    VerificationRequired {
        email: Option<String>,
        /// offline | clock
        reason: String,
    },
    DeviceLimit { devices: Vec<DeviceInfo>, max_devices: u32 },
    DeviceRevoked,
}

impl SubscriptionState {
    pub fn unlocked(&self) -> bool {
        matches!(self, SubscriptionState::Active { .. })
    }
}

pub struct Inputs<'a> {
    pub signed_in: bool,
    pub license: Option<&'a LicenseClaims>,
    pub verdict: Option<&'a Verdict>,
    pub now: u64,
    /// Latest wall-clock time seen.
    pub last_seen: u64,
    /// The latest server check failed (or none has finished since launch).
    pub offline: bool,
}

pub fn clock_rolled_back(now: u64, last_seen: u64) -> bool {
    now + CLOCK_ROLLBACK_TOLERANCE_SECONDS < last_seen
}

pub fn evaluate(input: &Inputs) -> SubscriptionState {
    if !input.signed_in {
        return SubscriptionState::SignedOut { error: None };
    }
    let email = input
        .license
        .map(|l| l.email.clone())
        .or_else(|| input.verdict.and_then(|v| v.email.clone()));
    if clock_rolled_back(input.now, input.last_seen) {
        return SubscriptionState::VerificationRequired { email, reason: "clock".into() };
    }
    // Never earlier than the latest time seen: freezing the clock offline
    // cannot keep a license alive.
    let effective_now = input.now.max(input.last_seen);
    if let Some(license) = input.license {
        if license.is_current(effective_now) {
            return SubscriptionState::Active {
                email: license.email.clone(),
                plan: license.plan.clone(),
                status: license.status.clone(),
                entitled_until: license.entitled_until,
                paid_until: if license.paid_until > 0 { license.paid_until } else { license.entitled_until },
                valid_until: license.valid_until,
                cancel_at_period_end: license.cancel_at_period_end,
                offline: input.offline,
            };
        }
        if input.now + CLOCK_SKEW_SECONDS < license.iat {
            return SubscriptionState::VerificationRequired { email, reason: "clock".into() };
        }
        // Lapsed locally. A renewal may have happened: only the server can tell.
        return if input.offline {
            SubscriptionState::VerificationRequired { email, reason: "offline".into() }
        } else {
            SubscriptionState::Loading
        };
    }
    if let Some(verdict) = input.verdict {
        return SubscriptionState::Expired {
            email,
            plan: verdict.plan.clone(),
            ended_at: verdict.ended_at,
            reason: verdict.reason.clone(),
        };
    }
    if input.offline {
        SubscriptionState::VerificationRequired { email, reason: "offline".into() }
    } else {
        SubscriptionState::Loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license_token::test_support::claims;

    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    fn eval(license: Option<&LicenseClaims>, verdict: Option<&Verdict>, now: u64, offline: bool) -> SubscriptionState {
        evaluate(&Inputs { signed_in: true, license, verdict, now, last_seen: NOW, offline })
    }

    #[test]
    fn signed_out_without_refresh_token() {
        let state = evaluate(&Inputs { signed_in: false, license: None, verdict: None, now: NOW, last_seen: 0, offline: false });
        assert_eq!(state, SubscriptionState::SignedOut { error: None });
    }

    #[test]
    fn valid_license_unlocks_even_offline() {
        let license = claims(NOW);
        assert!(eval(Some(&license), None, NOW + DAY, true).unlocked());
        match eval(Some(&license), None, NOW + DAY, true) {
            SubscriptionState::Active { offline, plan, .. } => {
                assert!(offline);
                assert_eq!(plan, "monthly");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn offline_too_long_locks() {
        let license = claims(NOW); // valid_until = NOW + 3 days
        let state = eval(Some(&license), None, NOW + 3 * DAY + 1, true);
        assert_eq!(state, SubscriptionState::VerificationRequired { email: Some(license.email.clone()), reason: "offline".into() });
        // Online: waiting on the check, not unlocked.
        assert_eq!(eval(Some(&license), None, NOW + 3 * DAY + 1, false), SubscriptionState::Loading);
    }

    #[test]
    fn server_verdict_locks_as_expired() {
        let verdict = Verdict { reason: "expired".into(), plan: Some("trial".into()), ended_at: Some(NOW - DAY), email: Some("a@b.c".into()) };
        match eval(None, Some(&verdict), NOW, false) {
            SubscriptionState::Expired { plan, ended_at, reason, .. } => {
                assert_eq!(plan.as_deref(), Some("trial"));
                assert_eq!(ended_at, Some(NOW - DAY));
                assert_eq!(reason, "expired");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn clock_set_back_requires_verification() {
        let license = claims(NOW);
        // Clock moved two days before the latest time seen.
        let state = evaluate(&Inputs { signed_in: true, license: Some(&license), verdict: None, now: NOW - 2 * DAY, last_seen: NOW, offline: true });
        assert!(matches!(state, SubscriptionState::VerificationRequired { ref reason, .. } if reason == "clock"));
        // License issued "in the future" relative to this clock.
        let state = evaluate(&Inputs { signed_in: true, license: Some(&license), verdict: None, now: NOW - 3600, last_seen: NOW - 3600, offline: true });
        assert!(matches!(state, SubscriptionState::VerificationRequired { ref reason, .. } if reason == "clock"));
    }

    #[test]
    fn frozen_clock_cannot_keep_a_license_alive() {
        let license = claims(NOW); // valid_until = NOW + 3 days
        // Clock frozen at NOW + 2.5 days while 3 days + 1 s of real time passed.
        let state = evaluate(&Inputs { signed_in: true, license: Some(&license), verdict: None, now: NOW + 5 * DAY / 2, last_seen: NOW + 3 * DAY + 1, offline: true });
        assert!(!state.unlocked(), "{state:?}");
        // Frozen far behind real time: online verification required.
        let state = evaluate(&Inputs { signed_in: true, license: Some(&license), verdict: None, now: NOW + 3600, last_seen: NOW + 2 * DAY, offline: true });
        assert!(matches!(state, SubscriptionState::VerificationRequired { ref reason, .. } if reason == "clock"));
    }

    #[test]
    fn nothing_known_yet() {
        assert_eq!(eval(None, None, NOW, false), SubscriptionState::Loading);
        assert!(matches!(eval(None, None, NOW, true), SubscriptionState::VerificationRequired { .. }));
    }
}
