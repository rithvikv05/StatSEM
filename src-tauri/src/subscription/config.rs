//! Subscription settings. URLs are fixed at compile time; release builds must
//! set them (see build.rs and docs/SUBSCRIPTIONS.md).

use std::time::Duration;

/// Supabase Edge Functions base URL.
pub const API_URL: &str = match option_env!("STATSEM_API_URL") {
    Some(url) => url,
    None => "http://127.0.0.1:54321/functions/v1",
};

/// The website (sign-in hand-off, pricing, account).
pub const WEB_URL: &str = match option_env!("STATSEM_WEB_URL") {
    Some(url) => url,
    None => "http://localhost:5190",
};

/// OS keychain entry holding this computer's refresh token.
pub const KEYCHAIN_SERVICE: &str = "com.punyapratap.pls-sem-desktop.subscription";
pub const KEYCHAIN_ACCOUNT: &str = "refresh-token";

/// How often the server is asked while the license is valid.
const RECHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);
/// Retry interval after a failed (offline) check while the license is still valid.
pub const OFFLINE_RETRY_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// Local expiry check; also the retry interval while locked.
pub const TICK: Duration = Duration::from_secs(60);
/// Wall clock moving this much further than the monotonic clock = the computer slept.
pub const SLEEP_DETECT_SECONDS: u64 = 5 * 60;
/// Wall clock earlier than the latest time seen by more than this = clock set back.
pub const CLOCK_ROLLBACK_TOLERANCE_SECONDS: u64 = 24 * 3600;
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

pub fn recheck_interval() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(seconds) = std::env::var("STATSEM_RECHECK_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
    {
        return Duration::from_secs(seconds);
    }
    RECHECK_INTERVAL
}

/// Development only: `STATSEM_LICENSE_DISABLED=1 npm run dev` skips sign-in
/// and lets the engine run without a license. Compiled out of release builds.
pub fn dev_bypass() -> bool {
    // Never in builds made with the production key (the engine ignores it too).
    cfg!(debug_assertions)
        && !crate::license_token::IS_PRODUCTION_KEY
        && std::env::var("STATSEM_LICENSE_DISABLED").is_ok_and(|v| v == "1")
}
