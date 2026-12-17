//! Identifies this computer for the per-account device limit.

use sha2::{Digest, Sha256};
use std::path::Path;

/// Stable, anonymous id: SHA-256 of the OS machine id (IOPlatformUUID on
/// macOS, MachineGuid on Windows, /etc/machine-id on Linux). Survives OS
/// updates and app reinstalls. Falls back to a random id stored on disk.
pub fn fingerprint(data_dir: &Path) -> String {
    let raw = machine_uid::get()
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| fallback_id(data_dir));
    hex(&Sha256::digest(format!("statsem-device-v1:{raw}").as_bytes()))
}

fn fallback_id(data_dir: &Path) -> String {
    let path = data_dir.join("device-id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        if !id.trim().is_empty() {
            return id.trim().to_owned();
        }
    }
    let id = super::random_token(32);
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(&path, &id);
    id
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Human-readable computer name shown on the account page.
pub fn name() -> String {
    let from_command = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .filter(|name| !name.is_empty())
    };
    let name = if cfg!(target_os = "windows") {
        std::env::var("COMPUTERNAME").ok()
    } else if cfg!(target_os = "macos") {
        from_command("scutil", &["--get", "ComputerName"])
    } else {
        None
    }
    .or_else(|| from_command("hostname", &[]))
    .unwrap_or_else(|| "Computer".into());
    name.chars().filter(|c| !c.is_control()).take(100).collect()
}

pub fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fingerprint_is_stable_hex() {
        let dir = std::env::temp_dir().join("statsem-device-test");
        let first = super::fingerprint(&dir);
        assert_eq!(first, super::fingerprint(&dir));
        assert_eq!(first.len(), 64);
        assert!(first.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    }
}
