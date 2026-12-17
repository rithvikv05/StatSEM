//! Signed subscription licenses, shared by the engine and the desktop shell
//! (the shell includes this file with `#[path]`).
//!
//! A license is `base64url(payload JSON) "." base64url(Ed25519 signature)`,
//! issued by the StatSEM license server (cloud/supabase/functions/_shared/license.ts).
//! Only the server holds the private key; the public key is compiled in here.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

/// Development key: matches `LICENSE_SIGNING_KEY` in the git-ignored
/// cloud/supabase/functions/.env made by `node tools/generate-license-keys.mjs dev`.
const DEV_PUBLIC_KEY: &str = "D/rhUAlZzyW+SpUHCcO9sg9EDhQAt5XixsaLhK2V/TQ=";

/// Release builds take the production key from `STATSEM_LICENSE_PUBLIC_KEY` at
/// compile time (the desktop shell's build script refuses to build without it).
/// True when built with the production key. Development switches (such as
/// STATSEM_LICENSE_DISABLED) are ignored in such builds, so a production
/// installation cannot be unlocked by setting an environment variable.
pub const IS_PRODUCTION_KEY: bool = option_env!("STATSEM_LICENSE_PUBLIC_KEY").is_some();

pub const PUBLIC_KEY: &str = match option_env!("STATSEM_LICENSE_PUBLIC_KEY") {
    Some(key) => key,
    None => DEV_PUBLIC_KEY,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LicenseClaims {
    pub v: u32,
    /// Account (user) id.
    pub sub: String,
    pub email: String,
    /// "trial", "monthly" or "yearly".
    pub plan: String,
    /// "trialing", "active", "past_due" or "cancelled".
    pub status: String,
    pub device_id: String,
    /// Fingerprint of the computer this license was issued to.
    pub fp: String,
    /// Issued at (unix seconds).
    pub iat: u64,
    /// When the subscription or trial itself ends (unix seconds).
    pub entitled_until: u64,
    /// End of the last paid period (or the trial end): the date shown as
    /// "renews on". Access may continue a little past it while a renewal is
    /// collected (entitled_until). 0 in licenses issued before this field.
    #[serde(default)]
    pub paid_until: u64,
    /// The license stops working after this moment (unix seconds).
    pub valid_until: u64,
    #[serde(default)]
    pub cancel_at_period_end: bool,
}

impl LicenseClaims {
    /// True while `now` (unix seconds) is inside the license's validity window.
    /// A license "issued in the future" means the clock was set back.
    pub fn is_current(&self, now: u64) -> bool {
        now <= self.valid_until && now + CLOCK_SKEW_SECONDS >= self.iat
    }
}

/// Tolerated difference between this computer's clock and the server's.
pub const CLOCK_SKEW_SECONDS: u64 = 10 * 60;

fn verifying_key(encoded: &str) -> Result<VerifyingKey, String> {
    let bytes = STANDARD
        .decode(encoded.trim())
        .map_err(|_| "Invalid license public key".to_string())?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "License public key must be 32 bytes".to_string())?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| "Invalid license public key".to_string())
}

/// Checks the signature and format. Does NOT check times or the device: the
/// caller decides what an expired or foreign license means.
pub fn verify(token: &str) -> Result<LicenseClaims, String> {
    verify_with_key(token, PUBLIC_KEY)
}

pub fn verify_with_key(token: &str, public_key: &str) -> Result<LicenseClaims, String> {
    let (body, signature) = token
        .trim()
        .split_once('.')
        .ok_or("Malformed license")?;
    let body = URL_SAFE_NO_PAD.decode(body).map_err(|_| "Malformed license")?;
    let signature = URL_SAFE_NO_PAD
        .decode(signature)
        .map_err(|_| "Malformed license")?;
    let signature = Signature::from_slice(&signature).map_err(|_| "Malformed license")?;
    verifying_key(public_key)?
        .verify_strict(&body, &signature)
        .map_err(|_| "License signature is not valid".to_string())?;
    let claims: LicenseClaims =
        serde_json::from_slice(&body).map_err(|_| "Malformed license".to_string())?;
    if claims.v != 1 {
        return Err("Unsupported license version".into());
    }
    Ok(claims)
}

/// Current time as unix seconds.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
pub mod test_support {
    //! Signs licenses with a fixed test key so both crates can test verification.
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub const TEST_SECRET: [u8; 32] = [7; 32];

    pub fn test_public_key() -> String {
        STANDARD.encode(SigningKey::from_bytes(&TEST_SECRET).verifying_key().to_bytes())
    }

    pub fn sign(claims: &LicenseClaims) -> String {
        let body = serde_json::to_vec(claims).unwrap();
        let signature = SigningKey::from_bytes(&TEST_SECRET).sign(&body);
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&body),
            URL_SAFE_NO_PAD.encode(signature.to_bytes())
        )
    }

    pub fn claims(now: u64) -> LicenseClaims {
        LicenseClaims {
            v: 1,
            sub: "user-1".into(),
            email: "a@example.com".into(),
            plan: "monthly".into(),
            status: "active".into(),
            device_id: "device-1".into(),
            fp: "f".repeat(64),
            iat: now,
            entitled_until: now + 30 * 86_400,
            paid_until: now + 30 * 86_400,
            valid_until: now + 3 * 86_400,
            cancel_at_period_end: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn accepts_a_correctly_signed_license() {
        let claims = claims(1_800_000_000);
        let token = sign(&claims);
        assert_eq!(verify_with_key(&token, &test_public_key()).unwrap(), claims);
    }

    #[test]
    fn rejects_tampered_payload_and_wrong_key() {
        let claims = claims(1_800_000_000);
        let token = sign(&claims);
        let (_, signature) = token.split_once('.').unwrap();
        let mut extended = claims.clone();
        extended.valid_until += 365 * 86_400;
        let forged = format!(
            "{}.{signature}",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&extended).unwrap())
        );
        assert!(verify_with_key(&forged, &test_public_key()).is_err());
        assert!(verify_with_key(&token, DEV_PUBLIC_KEY).is_err());
        assert!(verify_with_key("garbage", &test_public_key()).is_err());
        assert!(verify_with_key("a.b", &test_public_key()).is_err());
    }

    #[test]
    fn validity_window_and_clock_rollback() {
        let now = 1_800_000_000;
        let claims = claims(now);
        assert!(claims.is_current(now));
        assert!(claims.is_current(claims.valid_until));
        assert!(!claims.is_current(claims.valid_until + 1));
        assert!(claims.is_current(now - 60));
        assert!(!claims.is_current(now - 86_400));
    }

    #[test]
    fn embedded_public_key_parses() {
        assert!(verifying_key(PUBLIC_KEY).is_ok());
    }
}
