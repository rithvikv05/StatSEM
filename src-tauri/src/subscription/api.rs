//! Calls to the StatSEM license server (Supabase Edge Functions).

use super::config::{API_URL, HTTP_TIMEOUT};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub name: String,
    pub platform: String,
    pub last_seen_at: String,
}

/// Reply of desktop-exchange and license-check.
#[derive(Debug, Default, Deserialize)]
pub struct LicenseReply {
    /// ok | expired | no_subscription | device_revoked | device_limit
    #[serde(default)]
    pub status: String,
    pub license: Option<String>,
    pub plan: Option<String>,
    pub ended_at: Option<u64>,
    pub email: Option<String>,
    /// Only from desktop-exchange.
    pub refresh_token: Option<String>,
    pub devices: Option<Vec<DeviceInfo>>,
    pub max_devices: Option<u32>,
}

#[derive(Debug)]
pub enum ApiError {
    /// No answer (offline, DNS, timeout, server down): keep the current license.
    Unreachable(String),
    /// The server rejected the request (e.g. expired sign-in code).
    Rejected(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unreachable(message) => write!(f, "Could not reach the StatSEM server: {message}"),
            ApiError::Rejected(code) if code == "too_many_new_devices" => write!(
                f,
                "Too many new computers have signed in to this account recently. Try again later or contact support."
            ),
            ApiError::Rejected(code) => write!(f, "The StatSEM server rejected the request ({code})"),
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                // Use the operating system's trust store (works behind
                // institutional TLS-inspecting proxies).
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .user_agent(concat!("StatSEM/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn post(function: &str, body: serde_json::Value) -> Result<LicenseReply, ApiError> {
    let url = format!("{}/{function}", API_URL.trim_end_matches('/'));
    let mut response = agent()
        .post(&url)
        .send_json(&body)
        .map_err(|e| ApiError::Unreachable(e.to_string()))?;
    let status = response.status().as_u16();
    if status >= 500 {
        return Err(ApiError::Unreachable(format!("server error {status}")));
    }
    let value: serde_json::Value = response
        .body_mut()
        .read_json()
        .map_err(|e| ApiError::Unreachable(format!("invalid response: {e}")))?;
    if status >= 400 {
        let code = value.get("error").and_then(|e| e.as_str()).unwrap_or("error");
        return Err(ApiError::Rejected(code.to_owned()));
    }
    serde_json::from_value(value).map_err(|e| ApiError::Unreachable(format!("invalid response: {e}")))
}

pub fn exchange(
    code: &str,
    code_verifier: &str,
    fingerprint: &str,
    device_name: &str,
    platform: &str,
) -> Result<LicenseReply, ApiError> {
    post(
        "desktop-exchange",
        json!({
            "code": code,
            "code_verifier": code_verifier,
            "fingerprint": fingerprint,
            "device_name": device_name,
            "platform": platform,
        }),
    )
}

pub fn check(refresh_token: &str, fingerprint: &str) -> Result<LicenseReply, ApiError> {
    post("license-check", json!({ "refresh_token": refresh_token, "fingerprint": fingerprint }))
}

pub fn sign_out(refresh_token: &str) -> Result<(), ApiError> {
    post("device-signout", json!({ "refresh_token": refresh_token })).map(|_| ())
}
