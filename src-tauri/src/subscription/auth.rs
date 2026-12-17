//! Browser sign-in (RFC 8252 loopback redirect + PKCE).
//!
//! 1. Listen on a random 127.0.0.1 port.
//! 2. Open `<website>/desktop-login?port&state&challenge` in the system browser
//!    (Google and Microsoft refuse sign-in inside embedded webviews).
//! 3. The website redirects to `http://127.0.0.1:<port>/callback?code&state`.
//! 4. Redeem the code with the PKCE verifier at the license server.

use super::api::{self, ApiError, LicenseReply};
use super::config::{SIGN_IN_TIMEOUT, WEB_URL};
use super::{device, random_token};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const CANCELLED: &str = "cancelled";

pub fn sign_in(fingerprint: &str, cancel: &AtomicBool) -> Result<LicenseReply, String> {
    let verifier = random_token(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_token(24);

    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let url = format!(
        "{}/desktop-login?port={port}&state={state}&challenge={challenge}",
        WEB_URL.trim_end_matches('/')
    );
    crate::external_url::open_external(&url)
        .map_err(|e| format!("Could not open your web browser: {e}"))?;

    let deadline = Instant::now() + SIGN_IN_TIMEOUT;
    let code = loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        if Instant::now() > deadline {
            return Err("Sign-in timed out. Please try again.".into());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(code) = handle_callback(stream, &state) {
                    break code;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.to_string()),
        }
    };

    api::exchange(&code, &verifier, fingerprint, &device::name(), device::platform()).map_err(|e| match e {
        ApiError::Rejected(code) if code == "invalid_code" => {
            "The sign-in link expired. Please try again.".to_string()
        }
        other => other.to_string(),
    })
}

/// Reads one HTTP request. Returns the code if it is a valid callback.
fn handle_callback(mut stream: TcpStream, expected_state: &str) -> Option<String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request_line = String::new();
    BufReader::new((&stream).take(8192)).read_line(&mut request_line).ok()?;

    let target = request_line.strip_prefix("GET ")?.split(' ').next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        respond(&mut stream, "404 Not Found", "Not found", "");
        return None;
    }
    let param = |name: &str| {
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == name).then(|| percent_decode(value))
        })
    };
    match (param("code"), param("state")) {
        (Some(code), Some(state)) if !code.is_empty() && constant_time_eq(&state, expected_state) => {
            respond(
                &mut stream,
                "200 OK",
                "You're signed in",
                "Return to the StatSEM app. You can close this tab.",
            );
            Some(code)
        }
        _ => {
            respond(
                &mut stream,
                "400 Bad Request",
                "Sign-in link not recognised",
                "Go back to StatSEM and click Sign in again.",
            );
            None
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, title: &str, message: &str) {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>StatSEM</title></head>\
         <body style=\"font-family:system-ui,sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;background:#f6f7f9\">\
         <div style=\"background:#fff;border:1px solid #e5e7eb;border-radius:12px;padding:32px 40px;text-align:center\">\
         <h1 style=\"font-size:22px;margin:0 0 8px\">{title}</h1><p style=\"color:#6b7280;margin:0\">{message}</p></div></body></html>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(high), Some(low)) => {
                    out.push(high << 4 | low);
                    i += 3;
                    continue;
                }
                _ => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callback(request: &str, state: &str) -> (Option<String>, String) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.write_all(request.as_bytes()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        let code = handle_callback(stream, state);
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        (code, response)
    }

    #[test]
    fn accepts_matching_state_only() {
        let (code, response) = callback("GET /callback?code=abc123&state=s1 HTTP/1.1\r\n\r\n", "s1");
        assert_eq!(code.as_deref(), Some("abc123"));
        assert!(response.starts_with("HTTP/1.1 200"));

        let (code, response) = callback("GET /callback?code=abc123&state=wrong HTTP/1.1\r\n\r\n", "s1");
        assert!(code.is_none());
        assert!(response.starts_with("HTTP/1.1 400"));

        let (code, response) = callback("GET /favicon.ico HTTP/1.1\r\n\r\n", "s1");
        assert!(code.is_none());
        assert!(response.starts_with("HTTP/1.1 404"));

        let (code, _) = callback("POST /callback?code=a&state=s1 HTTP/1.1\r\n\r\n", "s1");
        assert!(code.is_none());
    }

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(percent_decode("a%2Bb%3D"), "a+b=");
        assert_eq!(percent_decode("abc_-"), "abc_-");
        assert_eq!(percent_decode("bad%zz"), "bad%zz");
        assert_eq!(percent_decode("end%"), "end%");
    }
}
