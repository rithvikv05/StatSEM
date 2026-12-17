//! Local persistence: the refresh token in the OS keychain, and the last
//! signed license plus clock high-water mark in the app data folder. Editing
//! the file cannot extend access because the license is signed.

use super::config::{KEYCHAIN_ACCOUNT, KEYCHAIN_SERVICE};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What the server last said when it did NOT issue a license.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// "expired" or "no_subscription".
    pub reason: String,
    pub plan: Option<String>,
    pub ended_at: Option<u64>,
    pub email: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Saved {
    /// Last signed license from the server.
    pub license: Option<String>,
    /// Set instead of `license` when the server reported no access.
    pub verdict: Option<Verdict>,
    /// Latest wall-clock time (unix seconds) this app has seen.
    #[serde(default)]
    pub last_seen: u64,
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(data_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&data_dir);
        Self { path: data_dir.join("subscription.json") }
    }

    pub fn load(&self) -> Saved {
        std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, saved: &Saved) {
        let Ok(bytes) = serde_json::to_vec_pretty(saved) else { return };
        // Write-then-rename so a crash never leaves a half-written file.
        let temp = self.path.with_extension("json.tmp");
        if std::fs::write(&temp, bytes).is_ok() {
            let _ = std::fs::rename(&temp, &self.path);
        }
    }
}

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT).map_err(|e| e.to_string())
}

pub fn load_refresh_token() -> Option<String> {
    entry().ok()?.get_password().ok().filter(|token| !token.is_empty())
}

pub fn save_refresh_token(token: &str) -> Result<(), String> {
    entry()?
        .set_password(token)
        .map_err(|e| format!("Could not save your sign-in to the system keychain: {e}"))
}

pub fn clear_refresh_token() {
    if let Ok(entry) = entry() {
        let _ = entry.delete_credential();
    }
}
