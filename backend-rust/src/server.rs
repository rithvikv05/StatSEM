//! Local HTTP compatibility server for the existing desktop frontend.
//! It binds only to loopback. Every request must carry the per-launch session
//! token that is generated here and handed to the desktop shell over the
//! private stdout pipe, so other local processes and web pages cannot use it.
use crate::{
    bootstrap, pipeline, power,
    project_store::{
        canonicalize_or_normalize, resolve_user_path, user_home_dir, Dataset, Results, Snapshot,
        Store,
    },
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::Instant,
};

struct BootstrapJob {
    status: String,
    current: usize,
    total: usize,
    started: Instant,
    cancel: Arc<AtomicBool>,
    results: Value,
    error: Option<String>,
}
static BOOTSTRAP_JOBS: OnceLock<Mutex<HashMap<String, Arc<Mutex<BootstrapJob>>>>> = OnceLock::new();
fn jobs() -> &'static Mutex<HashMap<String, Arc<Mutex<BootstrapJob>>>> {
    BOOTSTRAP_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn serve(host: &str, port: u16) -> Result<(), String> {
    if host != "127.0.0.1" && host != "localhost" {
        return Err("Native backend only permits loopback binding".into());
    }
    let listener = TcpListener::bind((host, port)).map_err(|e| e.to_string())?;
    // The desktop shell keeps our stdin open for its whole life. When it exits
    // or crashes, the pipe closes and the engine stops instead of lingering.
    // The same pipe carries subscription license updates (`LICENSE ...` lines).
    if std::env::var("STATSEM_EXIT_WITH_PARENT").is_ok_and(|v| v == "1") {
        thread::spawn(|| {
            let mut line = String::new();
            let mut stdin = std::io::stdin().lock();
            while stdin.read_line(&mut line).is_ok_and(|read| read > 0) {
                apply_license_line(&line, crate::license_token::PUBLIC_KEY);
                line.clear();
            }
            std::process::exit(0);
        });
    }
    let bound_port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let session = Arc::new(Session {
        token: new_session_token(),
        port: bound_port,
        allow_dev_origin: std::env::var("STATSEM_ALLOW_DEV_ORIGIN").is_ok_and(|v| v == "1"),
        // Development escape hatch for running the engine without the desktop
        // shell. Release desktop builds always remove this variable.
        // The development switch only works in builds made with the dev key.
        enforce_license: crate::license_token::IS_PRODUCTION_KEY
            || !std::env::var("STATSEM_LICENSE_DISABLED").is_ok_and(|v| v == "1"),
    });
    // The token travels only over the parent's stdout pipe: never argv, files or logs.
    println!("STATSEM_READY http://127.0.0.1:{bound_port} {}", session.token);
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    for stream in listener.incoming().flatten() {
        // Dataset imports and analyses may take appreciably longer than a UI
        // request. Handle each loopback connection independently so a slow
        // calculation can never freeze workspace navigation.
        let session = Arc::clone(&session);
        // Bound concurrent connections so a flood of idle sockets cannot exhaust
        // threads or memory; excess connections get an immediate 503.
        let Some(slot) = ConnectionSlot::acquire() else {
            let mut stream = stream;
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
            let _ = reject_http(&mut stream, "503 Service Unavailable", "The engine is busy; try again");
            continue;
        };
        thread::spawn(move || {
            let _slot = slot;
            // Short header timeout; handle() extends it once the request is authorized.
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(60)));
            let _ = handle(stream, &session);
        });
    }
    Ok(())
}
const MAX_HTTP_LINE: u64 = 32 * 1024;
const MAX_HTTP_HEADERS: usize = 64 * 1024;
const MAX_HTTP_BODY: usize = 256 * 1024 * 1024;

const MAX_CONNECTIONS: usize = 64;
static OPEN_CONNECTIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Counts an open connection for as long as it is alive.
struct ConnectionSlot;
impl ConnectionSlot {
    fn acquire() -> Option<Self> {
        let previous = OPEN_CONNECTIONS.fetch_add(1, Ordering::SeqCst);
        if previous >= MAX_CONNECTIONS {
            OPEN_CONNECTIONS.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self)
    }
}
impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        OPEN_CONNECTIONS.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Session {
    token: String,
    port: u16,
    /// Set by the desktop shell only for `tauri dev`, which serves the UI from Vite.
    allow_dev_origin: bool,
    /// Analyses need a valid subscription license (see `requires_license`).
    enforce_license: bool,
}

// ─── Subscription license ───────────────────────────────────────────────
// The desktop shell writes `LICENSE <signed token>` (or `LICENSE -` to lock)
// lines to our stdin whenever the subscription state changes. The engine
// verifies the signature itself, so editing the UI cannot unlock analyses.

/// The last verified license: (valid_until, issued_at) in unix seconds, plus a
/// monotonic deadline. Setting the computer's clock back or freezing it moves
/// the wall clock but not the monotonic one, so the license still runs out.
static LICENSE_WINDOW: Mutex<Option<(u64, u64, std::time::Instant)>> = Mutex::new(None);

fn license_active() -> bool {
    let window = *LICENSE_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::license_token::unix_now();
    window.is_some_and(|(valid_until, issued_at, deadline)| {
        now <= valid_until
            && now + crate::license_token::CLOCK_SKEW_SECONDS >= issued_at
            && std::time::Instant::now() <= deadline
    })
}

/// Monotonic deadline for a license applied now: the time left by the wall
/// clock, counted from no earlier than the moment it was issued.
fn monotonic_deadline(valid_until: u64, issued_at: u64) -> std::time::Instant {
    let now = crate::license_token::unix_now();
    let remaining = valid_until.saturating_sub(now.max(issued_at));
    std::time::Instant::now() + std::time::Duration::from_secs(remaining)
}

/// Applies one control line from the shell. Returns false for unknown lines.
fn apply_license_line(line: &str, public_key: &str) -> bool {
    let Some(value) = line.trim().strip_prefix("LICENSE ") else {
        return false;
    };
    let window = if value == "-" {
        None
    } else {
        crate::license_token::verify_with_key(value, public_key)
            .ok()
            .map(|claims| (claims.valid_until, claims.iat, monotonic_deadline(claims.valid_until, claims.iat)))
    };
    *LICENSE_WINDOW.lock().unwrap_or_else(|e| e.into_inner()) = window;
    true
}

/// Endpoints that keep working without a subscription: health, workspace
/// management and project open/save/import/export. Everything else (analyses,
/// bootstrap, power, MGA, data derivation, statistics) needs a license, so
/// endpoints added later are protected by default.
fn requires_license(path: &str) -> bool {
    const FREE_PROJECT_ROUTES: &[&str] = &[
        "open", "metadata", "catalog", "datasets", "load-data", "load-model", "load-results",
        "analysis-list", "hypotheses", "list-snapshots", "get-snapshot", "bootstrap-status",
        "bootstrap-cancel", "save-model", "save-results", "save-snapshot", "save-data-json",
        "delete-data", "delete-snapshot", "duplicate-model", "rename-data", "rename-model",
        "export-zip", "import-zip", "import-dataset", "import-file", "create-model-from-snapshot",
        "smartpls/detect", "smartpls/import",
    ];
    if matches!(path, "/" | "/health") || path.starts_with("/workspace/") {
        return false;
    }
    !path
        .strip_prefix("/project/")
        .is_some_and(|route| FREE_PROJECT_ROUTES.contains(&route))
}

/// 244 bits from the operating system CSPRNG (UUID v4 uses `getrandom`).
fn new_session_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

fn trusted_origin(origin: &str, session: &Session) -> bool {
    matches!(origin, "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost")
        || (session.allow_dev_origin
            && matches!(origin, "http://localhost:5185" | "http://127.0.0.1:5185"))
}

/// Rejects DNS-rebinding requests whose Host is not this loopback listener.
fn trusted_host(host: &str, session: &Session) -> bool {
    let port = session.port.to_string();
    host.rsplit_once(':').is_some_and(|(name, p)| {
        p == port && matches!(name, "127.0.0.1" | "localhost")
    })
}

/// Constant-time comparison so response timing does not reveal token prefixes.
fn token_matches(supplied: &str, expected: &str) -> bool {
    let (a, b) = (supplied.as_bytes(), expected.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn reject_http(stream: &mut TcpStream, status: &str, message: &str) -> Result<(), String> {
    let body = json!({"error": message}).to_string();
    write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len())
        .map_err(|error| error.to_string())
}

fn handle(mut stream: TcpStream, session: &Session) -> Result<(), String> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut line = String::new();
    (&mut reader).take(MAX_HTTP_LINE).read_line(&mut line).map_err(|e| e.to_string())?;
    if !line.ends_with("\r\n") || line.len() as u64 == MAX_HTTP_LINE {
        return reject_http(&mut stream, "400 Bad Request", "Invalid HTTP request line");
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let mut length = None;
    let mut origin = None;
    let mut host = None;
    let mut authorization = None;
    let mut header_bytes = 0;
    loop {
        line.clear();
        (&mut reader).take(MAX_HTTP_LINE).read_line(&mut line).map_err(|e| e.to_string())?;
        header_bytes += line.len();
        if header_bytes > MAX_HTTP_HEADERS || !line.ends_with("\r\n") || line.len() as u64 == MAX_HTTP_LINE {
            return reject_http(&mut stream, "431 Request Header Fields Too Large", "Invalid or excessive request headers");
        }
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                if length.is_some() {
                    return reject_http(&mut stream, "400 Bad Request", "Duplicate content length");
                }
                let Ok(size) = value.trim().parse::<usize>() else {
                    return reject_http(&mut stream, "400 Bad Request", "Invalid content length");
                };
                length = Some(size);
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                return reject_http(&mut stream, "400 Bad Request", "Transfer encoding is not supported");
            } else if name.eq_ignore_ascii_case("origin") {
                if origin.is_some() || !trusted_origin(value.trim(), session) {
                    return reject_http(&mut stream, "403 Forbidden", "Origin is not permitted");
                }
                origin = Some(value.trim().to_owned());
            } else if name.eq_ignore_ascii_case("host") {
                if host.is_some() {
                    return reject_http(&mut stream, "400 Bad Request", "Duplicate host");
                }
                host = Some(value.trim().to_owned());
            } else if name.eq_ignore_ascii_case("authorization") {
                if authorization.is_some() {
                    return reject_http(&mut stream, "400 Bad Request", "Duplicate authorization");
                }
                authorization = Some(value.trim().to_owned());
            }
        }
    }
    if !host.as_deref().is_some_and(|h| trusted_host(h, session)) {
        return reject_http(&mut stream, "403 Forbidden", "Host is not permitted");
    }
    // Browsers send CORS preflight without credentials; answer it without
    // running any route. Every other method needs the session token.
    if method == "OPTIONS" {
        return write_response(&mut stream, 204, &[], origin.as_deref());
    }
    let authorized = authorization
        .as_deref()
        .and_then(|value| value.strip_prefix("Bearer "))
        .is_some_and(|token| token_matches(token, &session.token));
    if !authorized {
        return reject_http(&mut stream, "401 Unauthorized", "Missing or invalid session token");
    }
    // Without a live subscription the user can still open, save and export
    // their work, but not run analyses. Checked before reading the body.
    let request_path = target.split_once('?').map_or(target.as_str(), |(path, _)| path);
    if session.enforce_license && requires_license(request_path) && !license_active() {
        let body = json!({
            "error": "subscription_required",
            "message": "Your StatSEM subscription is not active. Renew it to run analyses."
        });
        return write_response(&mut stream, 402, body.to_string().as_bytes(), origin.as_deref());
    }
    // Authorized clients may upload large datasets over loopback.
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(120)));
    let length = length.unwrap_or(0);
    if length > MAX_HTTP_BODY {
        return reject_http(&mut stream, "413 Content Too Large", "Request body exceeds 256 MiB");
    }
    let mut raw = Vec::new();
    (&mut reader).take(length as u64).read_to_end(&mut raw).map_err(|e|e.to_string())?;
    if raw.len()!=length {
        return reject_http(&mut stream, "400 Bad Request", "Incomplete request body");
    }
    let body = if raw.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&raw) {
            Ok(value) => value,
            Err(_) => return reject_http(&mut stream, "400 Bad Request", "Request body is not valid JSON"),
        }
    };
    let (path, query) = split_target(&target);
    // A bug in one analysis must not leave the app waiting on a dead connection.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| route(&method, path, &query, body)))
        .unwrap_or_else(|_| Err("The calculation stopped unexpectedly. Please report this problem.".into()));
    let (status, value) = match result {
        Ok(value) => (200, value),
        Err(error) => (400, json!({"error":error})),
    };
    let response = serde_json::to_vec(&value).map_err(|e| e.to_string())?;
    write_response(&mut stream, status, &response, origin.as_deref())
}

fn write_response(stream: &mut TcpStream, status: u16, response: &[u8], origin: Option<&str>) -> Result<(), String> {
    let reason = match status { 200 => "OK", 204 => "No Content", 402 => "Payment Required", _ => "Bad Request" };
    write!(stream,"HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Headers: Content-Type, Authorization\r\nAccess-Control-Allow-Methods: GET, POST, PATCH, OPTIONS\r\nAccess-Control-Max-Age: 600\r\nContent-Length: {}\r\nConnection: close\r\n",response.len()).map_err(|e|e.to_string())?;
    if let Some(origin) = origin {
        write!(
            stream,
            "Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"
        )
        .map_err(|e| e.to_string())?;
    }
    write!(stream, "\r\n").map_err(|e| e.to_string())?;
    stream.write_all(response).map_err(|e| e.to_string())?;
    Ok(())
}
fn split_target(target: &str) -> (&str, HashMap<String, String>) {
    let (path, raw) = target.split_once('?').unwrap_or((target, ""));
    let mut map = HashMap::new();
    for item in raw.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = item.split_once('=').unwrap_or((item, ""));
        map.insert(decode(k), decode(v));
    }
    (path, map)
}
fn decode(s: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = s.as_bytes().iter().copied();
    while let Some(c) = bytes.next() {
        if c == b'+' {
            out.push(b' ')
        } else if c == b'%' {
            let a = bytes.next().unwrap_or(b'0');
            let b = bytes.next().unwrap_or(b'0');
            let hex = |v| match v {
                b'0'..=b'9' => v - b'0',
                b'a'..=b'f' => v - b'a' + 10,
                b'A'..=b'F' => v - b'A' + 10,
                _ => 0,
            };
            out.push(hex(a) * 16 + hex(b))
        } else {
            out.push(c)
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn value<'a>(body: &'a Value, _query: &HashMap<String, String>, key: &str) -> Option<&'a Value> {
    body.get(key)
}
pub(crate) fn text(body: &Value, query: &HashMap<String, String>, key: &str) -> Option<String> {
    value(body, query, key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| query.get(key).cloned())
}
fn number(body: &Value, key: &str, default: usize) -> usize {
    body[key].as_u64().map(|v| v as usize).unwrap_or(default)
}
fn resolved_text_path(
    body: &Value,
    query: &HashMap<String, String>,
    key: &str,
    missing_msg: &str,
) -> Result<PathBuf, String> {
    let raw = text(body, query, key).ok_or_else(|| missing_msg.to_string())?;
    resolve_user_path(&raw)
}
fn workspace_folder(body: &Value, query: &HashMap<String, String>) -> Result<PathBuf, String> {
    resolved_text_path(body, query, "folder_path", "folder_path required")
}
pub(crate) fn project(body: &Value, query: &HashMap<String, String>) -> Result<Store, String> {
    let raw = text(body, query, "project_path")
        .or_else(|| text(body, query, "path"))
        .ok_or("project path is required")?;
    Ok(Store::new(resolve_user_path(&raw)?))
}
type DatasetRows = (Vec<String>, Vec<Vec<Value>>, Value);
pub(crate) fn dataset(body: &Value, query: &HashMap<String, String>) -> Result<DatasetRows, String> {
    if let (Some(columns), Some(rows)) = (body["columns"].as_array(), body["rows"].as_array()) {
        return Ok((
            columns
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            rows.iter().filter_map(Value::as_array).cloned().collect(),
            body["dataset_id"].clone(),
        ));
    }
    let store = project(body, query)?;
    let data = store.dataset(text(body, query, "dataset_id").as_deref())?;
    if data.is_null() {
        return Err("No dataset found in project".into());
    };
    Ok((
        data["columns"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_array)
            .cloned()
            .collect(),
        data["id"].clone(),
    ))
}
pub(crate) fn spec(body: &Value, query: &HashMap<String, String>) -> Result<Value, String> {
    if body["spec"].is_object() {
        return Ok(body["spec"].clone());
    }
    let store = project(body, query)?;
    let loaded = store.load_model(text(body, query, "model_id").as_deref())?;
    if loaded.is_null() {
        Err("No model found in project".into())
    } else {
        Ok(loaded["spec"].clone())
    }
}
fn workspace_file(path: &Path) -> PathBuf {
    path.join("workspace.json")
}
/// Resolves a study entry from `workspace.json` or a request inside `folder`.
/// Only `<name>.stsm` or `Archive/<name>.stsm` is accepted (no absolute paths,
/// `..`, drive or stream syntax, or symlinks), so a shared or edited workspace
/// file cannot point the app at, or make it move or delete, anything outside.
fn workspace_entry(folder: &Path, entry: &str) -> Result<PathBuf, String> {
    let parts = crate::study_io::study_entry_parts(entry)?;
    let path = folder.join(parts.join(std::path::MAIN_SEPARATOR_STR));
    if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!("Invalid study location: {entry}"));
    }
    Ok(path)
}

pub(crate) fn read_workspace(path: &Path) -> Result<Value, String> {
    workspace(path)
}
pub(crate) fn write_workspace(path: &Path, data: &Value) -> Result<(), String> {
    save_workspace(path, data)
}
pub(crate) fn safe_study_name(name: &str) -> String {
    safe_name(name)
}
pub(crate) fn create_workspace(folder: &Path, name: &str) -> Result<Value, String> {
    if folder.join("workspace.json").exists() {
        return Err("A workspace already exists in this folder".into());
    }
    let data = json!({"name":name,"created_at":now(),"modified_at":now(),"projects":[],"archived_projects":[]});
    save_workspace(folder, &data)?;
    fs::create_dir_all(folder.join("Archive")).map_err(|e| e.to_string())?;
    Ok(data)
}

fn workspace(path: &Path) -> Result<Value, String> {
    let file = workspace_file(path);
    let text = fs::read_to_string(file).map_err(|_| "Workspace not found".to_string())?;
    let mut ws: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    // Drop entries that point outside the workspace instead of trusting them.
    for key in ["projects", "archived_projects"] {
        if let Some(list) = ws.get_mut(key).and_then(Value::as_array_mut) {
            list.retain(|item| {
                item["path"].as_str().is_some_and(|entry| workspace_entry(path, entry).is_ok())
            });
        }
    }
    Ok(ws)
}
fn save_workspace(path: &Path, data: &Value) -> Result<(), String> {
    if path
        .components()
        .any(|c| matches!(c, std::path::Component::Normal(part) if part == "~"))
    {
        return Err(format!(
            "Unexpanded '~' directory component is not permitted in workspace path: {}",
            path.display()
        ));
    }
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    // Write then rename so a crash never leaves a truncated workspace.json.
    let temporary = path.join(".workspace.json.tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::rename(&temporary, workspace_file(path)).map_err(|e| {
        let _ = fs::remove_file(&temporary);
        e.to_string()
    })
}
fn route(
    method: &str,
    path: &str,
    query: &HashMap<String, String>,
    body: Value,
) -> Result<Value, String> {
    if method == "OPTIONS" {
        return Ok(json!({}));
    }
    match (method, path) {
        ("GET", "/") | ("GET", "/health") => {
            let home_dir = user_home_dir().ok().map(|p| canonicalize_or_normalize(&p));
            Ok(json!({"status":"ok","backend":"rust","python_runtime":false,"home_dir":home_dir}))
        }
        ("POST", "/workspace/create") => {
            let folder =
                resolved_text_path(&body, query, "folder_path", "folder_path is required")?;
            let name = text(&body, query, "name")
                .filter(|s| !s.trim().is_empty())
                .ok_or("name is required")?;
            let data = create_workspace(&folder, &name)?;
            let folder = canonicalize_or_normalize(&folder);
            Ok(json!({"status":"success","path":folder,"workspace":data}))
        }
        ("POST", "/workspace/open") => {
            let folder =
                resolved_text_path(&body, query, "folder_path", "folder_path is required")?;
            let data = workspace(&folder)?;
            Ok(json!({"status":"success","path":folder,"workspace":data}))
        }
        ("POST", "/workspace/add-project") => {
            let folder =
                resolved_text_path(&body, query, "folder_path", "folder_path is required")?;
            let name = text(&body, query, "project_name")
                .filter(|s| !s.trim().is_empty())
                .ok_or("project_name is required")?;
            let mut ws = workspace(&folder)?;
            let filename = format!("{}.stsm", safe_name(&name));
            let path = folder.join(&filename);
            Store::new(&path).create(&name)?;
            let canonical_project_path = canonicalize_or_normalize(&path);
            ws["projects"]
                .as_array_mut()
                .ok_or("Invalid workspace")?
                .push(json!({"path":filename,"name":name}));
            ws["modified_at"] = json!(now());
            save_workspace(&folder, &ws)?;
            Ok(json!({"status":"success","project_path":canonical_project_path,"project_name":name,"workspace":ws}))
        }
        ("POST", "/workspace/remove-project") => workspace_remove(query, &body, false),
        ("POST", "/workspace/delete-project") => workspace_remove(query, &body, true),
        ("POST", "/workspace/archive-project") => archive_project(query, &body),
        ("POST", "/workspace/restore-project") => restore_project(query, &body),
        ("POST", "/workspace/delete-archived-project") => delete_archived_project(query, &body),
        ("POST", "/workspace/archive") => archive_workspace(&workspace_folder(&body, query)?),
        ("POST", "/workspace/restore") => restore_workspace(&workspace_folder(&body, query)?),
        ("GET", "/workspace/archived-list") => archived_workspaces(),
        ("POST", "/project/open") => {
            let path = resolved_text_path(&body, query, "path", "path is required")?;
            if !path.is_file() {
                return Err("Project not found".into());
            }
            Ok(json!({"status":"success","path":canonicalize_or_normalize(&path)}))
        }
        ("GET", "/project/metadata") => project(&body, query)?.metadata(),
        ("GET", "/project/catalog") => project(&body, query)?.catalog(),
        ("POST", "/project/import-dataset") => import_dataset(&body, query),
        ("POST", "/project/catalog") => {
            let models = body["models"].as_array().ok_or("models are required")?;
            project(&body, query)?.save_catalog(&body["study"], models)
        }
        ("POST", "/workspace/detect_folder") => {
            Ok(crate::study_io::detect(&resolved_text_path(&body, query, "folder_path", "folder_path is required")?))
        }
        ("POST", "/project/export-zip") => crate::study_io::export_study_zip(
            &resolved_text_path(&body, query, "path", "path is required")?,
            &resolved_text_path(&body, query, "out_path", "out_path is required")?,
        ),
        ("POST", "/workspace/export-zip") => crate::study_io::export_workspace_zip(
            &resolved_text_path(&body, query, "workspace_path", "workspace_path is required")?,
            &resolved_text_path(&body, query, "out_path", "out_path is required")?,
        ),
        ("POST", "/project/import-file") => crate::study_io::import_study_file(
            &resolved_text_path(&body, query, "file_path", "file_path is required")?,
            &resolved_text_path(&body, query, "workspace_dir", "workspace_dir is required")?,
        ),
        ("POST", "/project/import-zip") => crate::study_io::import_study_zip(
            &resolved_text_path(&body, query, "zip_path", "zip_path is required")?,
            &resolved_text_path(&body, query, "workspace_dir", "workspace_dir is required")?,
        ),
        ("POST", "/workspace/import-zip") => crate::study_io::import_workspace_zip(
            &resolved_text_path(&body, query, "zip_path", "zip_path is required")?,
            &match text(&body, query, "target_parent_folder") {
                Some(raw) => resolve_user_path(&raw)?,
                None => default_workspaces_folder()?,
            },
        ),
        ("POST", "/project/smartpls/detect") => {
            Ok(crate::study_io::detect(&resolved_text_path(&body, query, "folder_path", "folder_path is required")?))
        }
        ("POST", "/project/smartpls/import") => crate::study_io::import_smartpls_project(
            &resolved_text_path(&body, query, "folder_path", "folder_path is required")?,
            &resolved_text_path(&body, query, "target_workspace_folder", "Choose a workspace first")?,
        ),
        ("POST", "/workspace/smartpls/import") => crate::study_io::import_smartpls_workspace(
            &resolved_text_path(&body, query, "folder_path", "folder_path is required")?,
            &default_workspaces_folder()?,
        ),
        ("POST", "/project/save-gsca-score-dataset") => save_gsca_scores(&body,query),
        ("GET", "/project/datasets") => Ok(json!({"datasets":project(&body,query)?.datasets()?})),
        ("GET", "/project/load-data") => {
            let data =
                project(&body, query)?.dataset(query.get("dataset_id").map(String::as_str))?;
            if data.is_null() {
                Err("Dataset not found".into())
            } else {
                Ok(data)
            }
        }
        ("POST", "/project/save-data-json") => {
            let store = project(&body, query)?;
            let data_groups = body
                .get("data_groups")
                .or_else(|| body.get("dataGroups"))
                .cloned()
                .unwrap_or(Value::Null);
            let parsed:Dataset=serde_json::from_value(json!({"id":body["dataset_id"],"name":body["dataset_name"].as_str().unwrap_or("Imported data"),"columns":body["columns"],"rows":body["rows"],"kind":"imported","data_groups":data_groups})).map_err(|e|e.to_string())?;
            store.save_dataset(parsed)
        }
        ("POST", "/project/delete-data") => {
            let store = project(&body, query)?;
            store.delete_dataset(text(&body, query, "dataset_id").as_deref().unwrap_or("1"))?;
            Ok(json!({"status":"success"}))
        }
        ("POST", "/project/rename-data") => {
            let id = text(&body, query, "dataset_id").ok_or("dataset_id required")?;
            let name = text(&body, query, "name").ok_or("name required")?;
            project(&body, query)?.rename_dataset(&id, &name)
        }
        ("POST", "/project/save-model") => {
            let store = project(&body, query)?;
            let spec = body["spec"].clone();
            let layout = body.get("diagram_layout").cloned().unwrap_or(Value::Null);
            store.save_model(&spec, &layout, text(&body, query, "model_id").as_deref())?;
            Ok(json!({"status":"success","validation":validate(&spec,None)}))
        }
        ("GET", "/project/load-model") => {
            let out =
                project(&body, query)?.load_model(query.get("model_id").map(String::as_str))?;
            Ok(out)
        }
        ("GET", "/project/hypotheses") => project(&body, query)?
            .hypotheses(query.get("model_id").map(String::as_str).unwrap_or("default")),
        ("POST", "/project/hypotheses") => {
            let model = text(&body, query, "model_id").unwrap_or_else(|| "default".into());
            let effect = body["effect_key"].as_str().ok_or("effect_key required")?;
            let value = body.get("hypothesis").ok_or("hypothesis required")?;
            project(&body, query)?.save_hypothesis(&model, effect, value)
        }
        ("POST", "/project/duplicate-model") => {
            let store = project(&body, query)?;
            store.duplicate_model(
                text(&body, query, "source_model_id")
                    .as_deref()
                    .ok_or("source_model_id required")?,
                text(&body, query, "new_model_id")
                    .as_deref()
                    .ok_or("new_model_id required")?,
            )
        }
        ("POST", "/project/rename-model") => project(&body, query)?.rename_model(
            text(&body, query, "model_id")
                .as_deref()
                .unwrap_or("default"),
            text(&body, query, "name")
                .as_deref()
                .ok_or("name required")?,
        ),
        ("POST", "/model/validate") => {
            Ok(validate(&body["spec"], body["dataset_columns"].as_array()))
        }
        ("POST", "/project/run-pls") => run_pls(&body, query),
        ("POST", "/project/bootstrap-start") => bootstrap_start(&body, query),
        ("POST", "/project/bootstrap-cancel") => {
            bootstrap_cancel(query.get("job_id").ok_or("job_id required")?)
        }
        ("GET", "/project/bootstrap-status") => {
            bootstrap_status(query.get("job_id").ok_or("job_id required")?)
        }
        ("GET", "/project/load-results") => Ok(project(&body, query)?.load_results(
            query.get("algorithm").map(String::as_str).unwrap_or("pls"),
            query.get("model_id").map(String::as_str),
            Some(query.get("analysis_type").map(String::as_str).unwrap_or("pls")),
        )?),
        ("POST", "/project/save-results") => {
            let store = project(&body, query)?;
            let item: Results = serde_json::from_value(body.clone()).map_err(|e| e.to_string())?;
            store.save_results(item)
        }
        ("GET", "/project/dataset-statistics") => {
            let id = query.get("dataset_id").ok_or("dataset_id required")?;
            Ok(json!({"results":project(&body,query)?.list_dataset_statistics(id)?}))
        }
        ("GET", "/project/analysis-list") => Ok(json!({"analyses":project(&body,query)?.list_analysis_types(query.get("model_id").map(String::as_str))?})),
        ("POST", "/project/save-snapshot") => {
            let store = project(&body, query)?;
            let item: Snapshot = serde_json::from_value(json!({
                "name": body["name"],
                "description": body["description"],
                "algorithm": body["algorithm"],
                "results": body["results"],
                "spec": body["spec"],
                "diagram_layout": body["diagram_layout"],
                "source_model_id": body["source_model_id"]
            })).map_err(|e| e.to_string())?;
            let snap = store.save_snapshot(item)?;
            Ok(json!({
                "id": snap["id"],
                "name": snap["name"],
                "description": snap["description"],
                "algorithm": snap["algorithm"],
                "created_at": snap["created_at"],
                "source_model_id": snap["source_model_id"],
                "snapshot": snap
            }))
        }
        ("GET", "/project/list-snapshots") => project(&body, query)?.list_snapshots(),
        ("GET", "/project/get-snapshot") => project(&body, query)?.snapshot(
            query
                .get("snapshot_id")
                .map(String::as_str)
                .ok_or("snapshot_id required")?,
        ),
        ("POST", "/project/delete-snapshot") => {
            project(&body, query)?.delete_snapshot(
                text(&body, query, "snapshot_id")
                    .as_deref()
                    .ok_or("snapshot_id required")?,
            )?;
            Ok(json!({"status":"success"}))
        }
        ("POST", "/project/create-model-from-snapshot") => project(&body, query)?
            .model_from_snapshot(
                text(&body, query, "snapshot_id")
                    .as_deref()
                    .ok_or("snapshot_id required")?,
                text(&body, query, "new_model_id")
                    .as_deref()
                    .ok_or("new_model_id required")?,
                text(&body, query, "new_model_name")
                    .as_deref()
                    .ok_or("new_model_name required")?,
            ),
        ("POST", "/data/derive") => derive(&body, query),
        ("POST", "/analysis/compare-prediction") => {
            let (columns, rows, _) = dataset(&body, query)?;
            let ids = body["snapshot_ids"].as_array().ok_or("Select two saved models")?;
            if ids.len() != 2 || ids[0] == ids[1] { return Err("Select two different saved models".into()); }
            let store = project(&body, query)?;
            let first = store.snapshot(ids[0].as_str().ok_or("Invalid snapshot")?)?;
            let second = store.snapshot(ids[1].as_str().ok_or("Invalid snapshot")?)?;
            if first.is_null() || second.is_null() { return Err("Saved model not found".into()); }
            let options: crate::predict::Options = serde_json::from_value(body["options"].clone()).map_err(|e| e.to_string())?;
            let results = crate::predict::compare(columns, rows, [first["spec"].clone(), second["spec"].clone()], body.get("settings").cloned().unwrap_or_else(|| json!({})), options)?;
            Ok(json!({"status":"success","results":results}))
        }
        ("POST", "/data/groups/generate") => {
            let (columns, rows, _) = dataset(&body, query)?;
            crate::data_groups::categorical(
                columns,
                rows,
                text(&body, query, "column").ok_or("column required")?,
                number(&body, "min_size", 10),
                number(&body, "max_paths_predictors", 2),
            )
        }
        ("POST", "/power/calculate") => power_route(&body),
        ("POST", "/power/plan") => power::analyze(&body),
        ("POST", "/dataset/statistics") => crate::dataset_statistics::calculate(&body),
        ("GET", "/power/table") => Ok(
            json!({"status":"success","results":power::table(query.get("alpha").and_then(|v|v.parse().ok()).unwrap_or(0.05),query.get("target_power").and_then(|v|v.parse().ok()).unwrap_or(0.8))?}),
        ),
        _ if path.starts_with("/mga/") => crate::mga::routes::handle(path, &body, query),
        _ if path.starts_with("/analysis/") => analysis(path, &body, query),
        _ => Err(format!(
            "Native backend route not implemented: {method} {path}"
        )),
    }
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s: String = s.trim().chars().take(120).collect();
    if s.is_empty() {
        return "Untitled study".into();
    }
    // Windows reserves these device names regardless of extension.
    let upper = s.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit());
    if reserved { format!("{s}_") } else { s }
}
fn workspace_remove(
    query: &HashMap<String, String>,
    body: &Value,
    delete: bool,
) -> Result<Value, String> {
    let folder = workspace_folder(body, query)?;
    let filename = text(body, query, "project_filename").ok_or("project_filename required")?;
    let mut ws = workspace(&folder)?;
    let projects = ws["projects"].as_array_mut().ok_or("Invalid workspace")?;
    // Only a project registered in this workspace can be removed or deleted.
    let index = projects
        .iter()
        .position(|project| project["path"] == filename.as_str())
        .ok_or("Project not found in this workspace")?;
    let item = projects.remove(index);
    if delete {
        let file = workspace_entry(&folder, item["path"].as_str().unwrap_or(""))?;
        if file.is_file() {
            fs::remove_file(file).map_err(|e| e.to_string())?;
        }
    }
    ws["modified_at"] = json!(now());
    save_workspace(&folder, &ws)?;
    Ok(json!({"status":"success","workspace":ws}))
}
fn project_index(list: &[Value], filename: &str) -> Option<usize> {
    let wanted = Path::new(filename).file_name()?.to_str()?;
    list.iter().position(|item| {
        item["path"]
            .as_str()
            .and_then(|path| Path::new(path).file_name())
            .and_then(|name| name.to_str())
            == Some(wanted)
    })
}
fn archive_project(query: &HashMap<String, String>, body: &Value) -> Result<Value, String> {
    let folder = workspace_folder(body, query)?;
    let filename = text(body, query, "project_filename").ok_or("project_filename required")?;
    let mut ws = workspace(&folder)?;
    let projects = ws["projects"].as_array_mut().ok_or("Invalid workspace")?;
    let index = project_index(projects, &filename).ok_or("Project not found")?;
    let mut item = projects.remove(index);
    let base = Path::new(item["path"].as_str().ok_or("Project path missing")?)
        .file_name()
        .ok_or("Invalid project path")?
        .to_os_string();
    let source = workspace_entry(&folder, item["path"].as_str().unwrap_or(""))?;
    let destination = folder.join("Archive").join(&base);
    fs::create_dir_all(folder.join("Archive")).map_err(|e| e.to_string())?;
    if destination.exists() {
        return Err("An archived study with this file name already exists".into());
    }
    if source.exists() {
        fs::rename(&source, &destination).map_err(|e| e.to_string())?
    };
    let relative = Path::new("Archive")
        .join(&base)
        .to_string_lossy()
        .into_owned();
    item["path"] = json!(relative);
    item["relative_path"] = item["path"].clone();
    item["archived_at"] = json!(now());
    ws["archived_projects"]
        .as_array_mut()
        .ok_or("Invalid workspace")?
        .push(item);
    ws["modified_at"] = json!(now());
    save_workspace(&folder, &ws)?;
    Ok(json!({"status":"archived","new_path":destination,"workspace":ws}))
}
fn restore_project(query: &HashMap<String, String>, body: &Value) -> Result<Value, String> {
    let folder = workspace_folder(body, query)?;
    let filename = text(body, query, "project_filename").ok_or("project_filename required")?;
    let mut ws = workspace(&folder)?;
    let archived = ws["archived_projects"]
        .as_array_mut()
        .ok_or("Invalid workspace")?;
    let index = project_index(archived, &filename).ok_or("Archived project not found")?;
    let mut item = archived.remove(index);
    let base = Path::new(item["path"].as_str().ok_or("Project path missing")?)
        .file_name()
        .ok_or("Invalid project path")?
        .to_os_string();
    let source = workspace_entry(&folder, item["path"].as_str().unwrap_or(""))?;
    let destination = folder.join(&base);
    if destination.exists() {
        return Err("A study with this file name already exists in the workspace".into());
    }
    if source.exists() {
        fs::rename(&source, &destination).map_err(|e| e.to_string())?
    };
    let relative = base.to_string_lossy().into_owned();
    item["path"] = json!(relative);
    item.as_object_mut()
        .ok_or("Invalid project")?
        .remove("relative_path");
    item.as_object_mut()
        .ok_or("Invalid project")?
        .remove("archived_at");
    ws["projects"]
        .as_array_mut()
        .ok_or("Invalid workspace")?
        .push(item);
    ws["modified_at"] = json!(now());
    save_workspace(&folder, &ws)?;
    Ok(json!({"status":"restored","new_path":destination,"workspace":ws}))
}
fn delete_archived_project(query: &HashMap<String, String>, body: &Value) -> Result<Value, String> {
    let folder = workspace_folder(body, query)?;
    let filename = text(body, query, "project_filename").ok_or("project_filename required")?;
    let mut ws = workspace(&folder)?;
    let archived = ws["archived_projects"]
        .as_array_mut()
        .ok_or("Invalid workspace")?;
    let index = project_index(archived, &filename).ok_or("Archived project not found")?;
    let item = archived.remove(index);
    let file = workspace_entry(&folder, item["path"].as_str().ok_or("Project path missing")?)?;
    if file.is_file() {
        fs::remove_file(file).map_err(|e| e.to_string())?
    };
    ws["modified_at"] = json!(now());
    save_workspace(&folder, &ws)?;
    Ok(json!({"status":"deleted","workspace":ws}))
}
/// Reads a data file from disk in the engine and saves it into the study.
fn import_dataset(body: &Value, query: &HashMap<String, String>) -> Result<Value, String> {
    let file = resolved_text_path(body, query, "file_path", "file_path is required")?;
    let store = project(body, query)?;
    let data = crate::dataset_import::read(&file, text(body, query, "sheet").as_deref())?;
    let name = text(body, query, "dataset_name")
        .filter(|n| !n.trim().is_empty())
        .or_else(|| file.file_name().and_then(|n| n.to_str()).map(str::to_owned))
        .unwrap_or_else(|| "Imported data".into());
    let id = format!("ds_{}", uuid::Uuid::new_v4().simple());
    store.save_dataset(Dataset {
        id: Some(id.clone()),
        name: name.clone(),
        columns: data.columns.clone(),
        rows: data.rows.clone(),
        kind: "imported".into(),
        ..Default::default()
    })?;
    Ok(json!({"status":"success","id":id,"name":name,"columns":data.columns,"rows":data.rows,"sheets":data.sheets,"warnings":data.warnings}))
}
fn default_workspaces_folder() -> Result<PathBuf, String> {
    Ok(canonicalize_or_normalize(&user_home_dir()?).join("StatSEM").join("Workspaces"))
}
fn archive_root() -> Result<PathBuf, String> {
    let home = user_home_dir()?;
    let root = canonicalize_or_normalize(&home)
        .join("StatSEM")
        .join("Archive");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    Ok(canonicalize_or_normalize(&root))
}
fn unique_path(root: &Path, name: &str) -> PathBuf {
    let mut path = root.join(name);
    let mut n = 1;
    while path.exists() {
        path = root.join(format!("{name} ({n})"));
        n += 1;
    }
    path
}
fn archive_workspace(folder: &Path) -> Result<Value, String> {
    let mut ws = workspace(folder)?;
    let root = archive_root()?;
    let name = folder
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("Invalid workspace path")?;
    let destination = unique_path(&root, name);
    ws["original_path"] = json!(folder);
    ws["archived_at"] = json!(now());
    save_workspace(folder, &ws)?;
    fs::rename(folder, &destination).map_err(|e| e.to_string())?;
    Ok(
        json!({"status":"archived","old_path":folder,"new_path":destination,"name":name,"archived_at":ws["archived_at"]}),
    )
}
fn restore_workspace(folder: &Path) -> Result<Value, String> {
    let mut ws = workspace(folder)?;
    let requested = match ws["original_path"].as_str() {
        Some(raw) => resolve_user_path(raw)?,
        None => canonicalize_or_normalize(&user_home_dir()?)
            .join("StatSEM")
            .join("Workspaces")
            .join(ws["name"].as_str().unwrap_or("Workspace")),
    };
    let parent = requested.parent().ok_or("Invalid restore path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let parent = canonicalize_or_normalize(parent);
    let destination = unique_path(
        &parent,
        requested
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("Invalid restore path")?,
    );
    fs::rename(folder, &destination).map_err(|e| e.to_string())?;
    let destination = canonicalize_or_normalize(&destination);
    ws.as_object_mut()
        .ok_or("Invalid workspace")?
        .remove("original_path");
    ws.as_object_mut()
        .ok_or("Invalid workspace")?
        .remove("archived_at");
    ws["modified_at"] = json!(now());
    save_workspace(&destination, &ws)?;
    Ok(json!({"status":"restored","old_path":folder,"new_path":destination,"name":ws["name"]}))
}
fn archived_workspaces() -> Result<Value, String> {
    let root = archive_root()?;
    let mut entries = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            if let Ok(ws) = workspace(&entry.path()) {
                entries.push(json!({"id":entry.path(),"path":entry.path(),"name":ws["name"],"original_path":ws["original_path"],"archived_at":ws["archived_at"],"project_count":ws["projects"].as_array().map_or(0,Vec::len)}));
            }
        }
    }
    Ok(json!({"status":"success","workspaces":entries}))
}
fn validate(spec: &Value, columns: Option<&Vec<Value>>) -> Value {
    let constructs = spec["constructs"].as_array().cloned().unwrap_or_default();
    let ids: Vec<_> = constructs.iter().filter_map(|c| c["id"].as_str()).collect();
    let mut errors = Vec::new();
    for c in &constructs {
        if c["indicators"].as_array().is_none_or(Vec::is_empty) {
            errors.push(format!(
                "Construct '{}' has no indicators",
                c["id"].as_str().unwrap_or("")
            ));
        }
    }
    for p in spec["paths"].as_array().into_iter().flatten() {
        let from = p
            .get("from")
            .or_else(|| p.get("from_node"))
            .and_then(Value::as_str);
        let to = p
            .get("to")
            .or_else(|| p.get("to_node"))
            .and_then(Value::as_str);
        if from.is_none()
            || to.is_none()
            || !ids.contains(&from.unwrap_or(""))
            || !ids.contains(&to.unwrap_or(""))
        {
            errors.push("Path references an unknown construct".into());
        }
    }
    if let Some(columns) = columns {
        for c in &constructs {
            for indicator in c["indicators"].as_array().into_iter().flatten() {
                let id = indicator.as_str().unwrap_or("");
                let mapped = spec["indicators"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|i| i["id"] == id)
                    .and_then(|i| i.get("column"))
                    .and_then(Value::as_str)
                    .unwrap_or(id);
                if !columns.iter().any(|x| x.as_str() == Some(mapped)) {
                    errors.push(format!("Indicator column '{mapped}' not found"));
                }
            }
        }
    }
    let mut incoming = HashMap::<&str, usize>::new();
    for p in spec["paths"].as_array().into_iter().flatten() {
        if let Some(to) = p
            .get("to")
            .or_else(|| p.get("to_node"))
            .and_then(Value::as_str)
        {
            *incoming.entry(to).or_default() += 1;
        }
    }
    json!({"is_valid":errors.is_empty(),"errors":errors,"warnings":[],"exogenous_constructs":ids.iter().filter(|id|!incoming.contains_key(**id)).collect::<Vec<_>>(),"endogenous_constructs":ids.iter().filter(|id|incoming.contains_key(**id)).collect::<Vec<_>>(),"isolated_constructs":[]})
}
fn run_pls(body: &Value, query: &HashMap<String, String>) -> Result<Value, String> {
    let (columns, mut rows, dataset_id) = dataset(body, query)?;
    let spec = spec(body, query)?;
    let validation = validate(&spec, Some(&columns.iter().map(|s| json!(s)).collect()));
    if validation["is_valid"] != true {
        return Ok(json!({"status":"error","validation":validation,"error":"Model is invalid"}));
    };
    let mut settings = json!({"inner_weighting":body["scheme"].as_str().unwrap_or("path"),"max_iter":number(body,"max_iter",300),"tolerance":body["tol"].as_f64().unwrap_or(1e-7),"consistent":body["consistent"].as_bool().unwrap_or(false)});
    if let Some(input) = body.get("settings").and_then(Value::as_object) {
        for key in ["inner_weighting", "missing_treatment", "max_iter", "tolerance", "initial_weights", "individual_initial_weights", "weight_column", "result_type"] {
            if let Some(value) = input.get(key) { settings[key] = value.clone(); }
        }
    }
    if !["mean", "listwise", "none"].contains(&settings["missing_treatment"].as_str().unwrap_or("mean")) {
        return Err("This missing-data treatment is not available for model estimation".into());
    }
    if settings["initial_weights"] == "individual" {
        let weights = settings["individual_initial_weights"].as_object().ok_or("Provide initial indicator weights")?;
        let parsed = crate::model::parse(&spec)?;
        for block in parsed.blocks {
            if block.indicators.iter().any(|id| !weights.get(id).is_some_and(|v| v.as_f64().is_some_and(f64::is_finite))) ||
                !block.indicators.iter().any(|id| weights[id].as_f64().unwrap_or(0.0) != 0.0) {
                return Err(format!("Provide finite initial weights with at least one nonzero weight for {}", block.id));
            }
        }
    }
    let data_filter = body.pointer("/settings/data_filter").filter(|v| !v.is_null()).cloned();
    if let Some(filter) = &data_filter {
        let column = filter["column"].as_str().ok_or("Group variable is required")?;
        let value = filter.get("value").filter(|v| v.is_string() || v.is_number() || v.is_boolean()).ok_or("Invalid group value")?;
        let index = columns.iter().position(|c| c == column).ok_or("Group variable is not in the dataset")?;
        rows.retain(|row| row.get(index).is_some_and(|v| crate::grouping::equal(v, value)));
        if rows.is_empty() { return Err("The selected group has no observations".into()); }
    }
    if let Some(column) = settings["weight_column"].as_str() {
        let index = columns.iter().position(|c| c == column).ok_or("Weight variable is not in the dataset")?;
        let mut sum = 0.0;
        for row in &rows {
            let weight = row.get(index).map(crate::model::numeric).unwrap_or(f64::NAN);
            if !weight.is_finite() || weight <= 0.0 { return Err("Observation weights must be finite, positive numbers".into()); }
            sum += weight;
        }
        if !sum.is_finite() || sum <= 0.0 { return Err("At least one observation weight must be positive".into()); }
    }
    let mut results = pipeline::run(columns, rows, spec.clone(), settings)?;
    if let Some(filter) = data_filter { results["settings"]["data_filter"] = filter; }
    let store = project(body, query)?;
    let layout = body.get("diagram_layout").cloned().unwrap_or(Value::Null);
    store.save_model(&spec, &layout, text(body, query, "model_id").as_deref())?;
    store.save_results(Results {
        results: results.clone(),
        analysis_type: if body["consistent"].as_bool().unwrap_or(false) { "_saved_consistent_pls".into() } else { "pls".into() },
        spec,
        diagram_layout: layout,
        model_id: text(body, query, "model_id"),
        dataset_id: dataset_id.as_str().map(str::to_owned),
        ..Default::default()
    })?;
    Ok(json!({"status":"success","algorithm":"pls","results":results,"validation":validation}))
}
fn bootstrap_start(body: &Value, query: &HashMap<String, String>) -> Result<Value, String> {
    let (columns, mut rows, dataset_id) = dataset(body, query)?;
    let model = spec(body, query)?;
    let validation = validate(&model, Some(&columns.iter().map(|s| json!(s)).collect()));
    if validation["is_valid"] != true {
        return Err("Model validation failed".into());
    }
    let total = number(body, "n_boot", 500);
    if total < 2 { return Err("At least two bootstrap samples are required".into()); }
    let mode = body["mode"].as_str().unwrap_or("complete");
    let ci = body["ci_method"].as_str().unwrap_or("percentile");
    let alpha = body["significance_level"].as_f64().unwrap_or(0.05);
    let tails = body["tails"].as_str().unwrap_or("two");
    let direction = body["direction"].as_str().unwrap_or("positive");
    if !["basic", "complete"].contains(&mode) || !["percentile", "bias_corrected", "bca", "studentized"].contains(&ci) || (ci == "studentized" && number(body, "studentized_resamples", 50) < 10) || !["one", "two"].contains(&tails) || !["positive", "negative"].contains(&direction) || !(0.0..0.5).contains(&alpha) || alpha == 0.0 {
        return Err("Invalid bootstrap settings".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let job = Arc::new(Mutex::new(BootstrapJob {
        status: "running".into(),
        current: 0,
        total,
        started: Instant::now(),
        cancel: cancel.clone(),
        results: Value::Null,
        error: None,
    }));
    {
        let mut all = jobs().lock().map_err(|_| "Bootstrap jobs lock poisoned")?;
        // Finished jobs hold full results (including resample matrices); release
        // them once the app has had time to collect them.
        all.retain(|_, existing| {
            existing.lock().map_or(false, |j| {
                j.status == "running" || j.started.elapsed() < std::time::Duration::from_secs(15 * 60)
            })
        });
        all.insert(id.clone(), job.clone());
    }
    let path = text(body, query, "project_path")
        .or_else(|| text(body, query, "path"))
        .map(|raw| resolve_user_path(&raw))
        .transpose()?;
    let model_id = text(body, query, "model_id");
    let layout = body.get("diagram_layout").cloned().unwrap_or(Value::Null);
    let mut model_settings = json!({"inner_weighting":body["scheme"].as_str().unwrap_or("path"),"max_iter":number(body,"max_iter",300),"tolerance":body["tol"].as_f64().unwrap_or(1e-7),"missing_treatment":"mean"});
    if let Some(input) = body.get("settings").and_then(Value::as_object) { for (key, value) in input { model_settings[key] = value.clone(); } }
    if let Some(filter) = model_settings.get("data_filter").filter(|v| !v.is_null()) {
        let column = filter["column"].as_str().ok_or("Group variable is required")?;
        let value = filter.get("value").filter(|v| v.is_string() || v.is_number() || v.is_boolean()).ok_or("Invalid group value")?;
        let index = columns.iter().position(|c| c == column).ok_or("Group variable is not in the dataset")?;
        rows.retain(|row| row.get(index).is_some_and(|v| crate::grouping::equal(v, value)));
        if rows.is_empty() { return Err("The selected group has no observations".into()); }
    }
    model_settings["consistent"] = json!(body["consistent"].as_bool().unwrap_or(false));
    let options = bootstrap::Options {
        n_boot: total,
        seed: body["seed"].as_u64().or(Some(42)),
        scheme: model_settings["inner_weighting"].as_str().unwrap_or(body["scheme"].as_str().unwrap_or("path")).into(),
        consistent: body["consistent"].as_bool().unwrap_or(false),
        max_iter: model_settings["max_iter"].as_u64().map(|v| v as usize).unwrap_or_else(|| number(body, "max_iter", 300)),
        tol: model_settings["tolerance"].as_f64().unwrap_or_else(|| body["tol"].as_f64().unwrap_or(1e-7)),
        mode: mode.into(),
        ci_method: ci.into(),
        studentized_resamples: number(body, "studentized_resamples", 50),
        significance_level: alpha,
        tails: tails.into(),
        direction: direction.into(),
        n_workers: if body["parallel"].as_bool() == Some(false) { Some(1) } else { None },
        model_settings: model_settings.clone(),
        include_raw_samples: body["include_raw_samples"].as_bool().unwrap_or(true),
        include_histograms: body["include_histograms"].as_bool().unwrap_or(false),
        ..Default::default()
    };
    let parallel = body["parallel"].as_bool().unwrap_or(true);
    let dataset_name = text(body, query, "dataset_name");
    thread::spawn(move || {
        let progress_job = job.clone();
        let result = bootstrap::run_with_control(
            columns.clone(),
            rows.clone(),
            model.clone(),
            options,
            &cancel,
            &move |done, _| {
                if let Ok(mut j) = progress_job.lock() {
                    j.current = j.current.max(done);
                }
            },
        );
        match result {
            Ok(mut bootstrap_result) => {
                bootstrap_result["settings"]["parallel"] = json!(parallel);
                bootstrap_result["settings"]["kept_resample_estimates"] = json!(bootstrap_result.get("samples_matrix").is_some());
                if let Ok(job) = job.lock() {
                    bootstrap_result["elapsed_seconds"] = json!(job.started.elapsed().as_secs_f64());
                }
                let mut results = match pipeline::run(columns, rows, model.clone(), model_settings) {
                    Ok(results) => results,
                    Err(error) => {
                        if let Ok(mut job) = job.lock() {
                            job.status = "failed".into();
                            job.error = Some(format!("Could not calculate the reference model: {error}"));
                        }
                        return;
                    }
                };
                if results.is_object() {
                    if let Some(name) = dataset_name { results["dataset_name"] = json!(name); }
                    results["bootstrap"] = bootstrap_result.clone();
                    results["significance"] = bootstrap_result;
                }
                if let Some(path) = path {
                    let store = Store::new(path);
                    if let Err(error) = store.save_results(Results {
                        results: results.clone(),
                        analysis_type: if results["is_consistent"] == true || results["settings"]["consistent"] == true { "_saved_consistent_pls".into() } else { "pls".into() },
                        spec: model,
                        diagram_layout: layout,
                        model_id,
                        dataset_id: dataset_id.as_str().map(str::to_owned),
                        ..Default::default()
                    }) {
                        if let Ok(mut j) = job.lock() {
                            j.status = "failed".into();
                            j.error = Some(format!("Could not save bootstrap results: {error}"));
                        }
                        return;
                    }
                }
                if let Ok(mut j) = job.lock() {
                    j.status = "completed".into();
                    j.current = j.total;
                    j.results = results;
                }
            }
            Err(error) => {
                if let Ok(mut j) = job.lock() {
                    j.status = if cancel.load(Ordering::Relaxed) {
                        "cancelled".into()
                    } else {
                        "failed".into()
                    };
                    j.error = Some(error);
                }
            }
        }
    });
    Ok(json!({"status":"started","job_id":id,"n_boot":total}))
}
fn bootstrap_status(id: &str) -> Result<Value, String> {
    let job = jobs()
        .lock()
        .map_err(|_| "Bootstrap jobs lock poisoned")?
        .get(id)
        .cloned()
        .ok_or("Job not found")?;
    let j = job.lock().map_err(|_| "Bootstrap job lock poisoned")?;
    Ok(
        json!({"job_id":id,"status":j.status,"current":j.current,"total":j.total,"percent":if j.total==0{0.0}else{j.current as f64*100.0/j.total as f64},"elapsed_sec":j.started.elapsed().as_secs_f64(),"results":j.results,"error":j.error}),
    )
}
fn bootstrap_cancel(id: &str) -> Result<Value, String> {
    let job = jobs()
        .lock()
        .map_err(|_| "Bootstrap jobs lock poisoned")?
        .get(id)
        .cloned()
        .ok_or("Job not found")?;
    let mut j = job.lock().map_err(|_| "Bootstrap job lock poisoned")?;
    j.cancel.store(true, Ordering::Relaxed);
    j.status = "cancelled".into();
    Ok(json!({"status":"cancelled","job_id":id}))
}
fn derive(body: &Value, query: &HashMap<String, String>) -> Result<Value, String> {
    let (columns, rows, parent) = dataset(body, query)?;
    let result = crate::derived::apply(
        columns,
        rows,
        body["operation"].as_str().ok_or("operation required")?,
        body.get("params").cloned().unwrap_or(json!({})),
    )?;
    let store = project(body, query)?;
    let id = body["new_dataset_id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("derived-{}", uuid::Uuid::new_v4()));
    let name = body["name"].as_str().unwrap_or("Derived dataset");
    store.save_dataset(Dataset{id:Some(id),name:name.into(),columns:result["columns"].as_array().unwrap().iter().filter_map(Value::as_str).map(str::to_owned).collect(),rows:result["rows"].as_array().unwrap().iter().filter_map(Value::as_array).cloned().collect(),parent_id:parent.as_str().map(str::to_owned),kind:"derived".into(),derivation:json!({"operation":body["operation"],"params":body["params"],"meta":result["meta"]}),settings:Value::Null,data_groups:Value::Null})
}
fn power_route(body: &Value) -> Result<Value, String> {
    let target = body["target_power"].as_f64().unwrap_or(0.8);
    let options:power::Options=serde_json::from_value(json!({"n_samples":number(body,"n_samples",100),"n_predictors":number(body,"n_predictors",2),"r_squared":body["r_squared"],"effect_size_f2":body["effect_size_f2"],"alpha":body["alpha"].as_f64().unwrap_or(0.05),"target_power":target})).map_err(|e|e.to_string())?;
    let achieved = power::compute(&options)?;
    let minimum = power::minimum(&options)?;
    Ok(
        json!({"status":"success","achieved_power":achieved,"adequate_power":achieved>=target,"minimum_sample_size_required":minimum,"ten_times_rule":power::ten_times(number(body,"max_formative_indicators",1),number(body,"max_paths_into_construct",1)),"parameters":body}),
    )
}
fn save_gsca_scores(body: &Value, query: &HashMap<String,String>) -> Result<Value,String> {
    let store=project(body,query)?;
    let model_id=text(body,query,"model_id").ok_or("Choose a saved GSCA model.")?;
    let saved=store.load_results("pls",Some(&model_id),Some("gsca"))?;
    let original_id=saved["dataset_id"].as_str().ok_or("Run GSCA on a saved dataset first.")?;
    let original=store.dataset(Some(original_id))?;
    let scores=&saved["results"]["component_scores"];
    let names=scores["names"].as_array().ok_or("Run GSCA again to generate component scores.")?;
    let cases=scores["case_indices"].as_array().ok_or("Missing GSCA score row indices.")?;
    let values=scores["values"].as_array().ok_or("Missing GSCA scores.")?;
    if cases.len()!=values.len() || cases.is_empty() {
        return Err("Saved score rows are inconsistent.".into());
    }
    let (Some(columns),Some(rows))=(original["columns"].as_array(),original["rows"].as_array()) else {
        return Err("The source dataset is unavailable.".into());
    };
    let source_hash=crate::python_json::spec_hash(&json!({"columns":columns,"rows":rows}));
    if saved["dataset_hash"].as_str()!=Some(source_hash.as_str()) {
        return Err("The dataset differs from the one used for this GSCA run. Refit before creating a score dataset.".into());
    }
    let mut columns:Vec<_>=columns.iter().map(|v|v.as_str().map(str::to_owned).ok_or("Invalid source column")).collect::<Result<_,_>>()?;
    let unique=|columns:&[String],base:&str| {
        if !columns.iter().any(|v|v==base) {return base.to_owned();}
        (2..).map(|i|format!("{base} ({i})")).find(|n|!columns.contains(n)).unwrap()
    };
    let source_row=unique(&columns,"Source row");
    columns.push(source_row.clone());
    let mut score_columns=Vec::new();
    for name in names {
        let name=unique(&columns,name.as_str().ok_or("Invalid score name")?);
        columns.push(name.clone());
        score_columns.push(name);
    }
    let mut result_rows=Vec::with_capacity(values.len());
    for (case,values) in cases.iter().zip(values) {
        let i=case.as_u64().and_then(|v|v.checked_sub(1)).and_then(|v|usize::try_from(v).ok()).ok_or("Invalid score row index.")?;
        let mut row=rows.get(i).and_then(Value::as_array).cloned().ok_or("A source row used to fit GSCA is unavailable.")?;
        let values=values.as_array().filter(|v|v.len()==names.len() && v.iter().all(Value::is_number)).ok_or("Invalid score row.")?;
        row.push(case.clone());
        row.extend(values.iter().cloned());
        result_rows.push(row);
    }
    let id=format!("gsca-scores-{}",uuid::Uuid::new_v4());
    let name=body["name"].as_str().map(str::trim).filter(|v|!v.is_empty()).map(str::to_owned)
        .unwrap_or_else(||format!("{} · GSCA scores",original["name"].as_str().unwrap_or("Dataset")));
    store.save_dataset(Dataset { id:Some(id.clone()),name:name.clone(),columns:columns.clone(),rows:result_rows.clone(),
        parent_id:Some(original_id.into()),kind:"derived".into(),
        derivation:json!({"operation":"gsca_component_scores","model_id":model_id,"source_hash":source_hash,"run_created_at":saved["created_at"],"score_columns":score_columns,"source_row_column":source_row}),
        ..Default::default() })?;
    Ok(json!({"dataset_id":id,"dataset_name":name,"columns":columns,"rows":result_rows}))
}

fn analysis(path: &str, body: &Value, query: &HashMap<String, String>) -> Result<Value, String> {
    if (path.starts_with("/analysis/cbsem") || path.strip_prefix("/analysis/").is_some_and(|kind| crate::structural_models::ANALYSES.contains(&kind))) && (body.get("columns").is_some() || body.get("rows").is_some()) {
        if !body["columns"].as_array().is_some_and(|columns| columns.iter().all(Value::is_string))
            || !body["rows"].as_array().is_some_and(|rows| rows.iter().all(Value::is_array)) {
            return Err("Provide both named columns and observation rows, or select a saved dataset.".into());
        }
    }
    let (columns, mut rows, dataset_id) = dataset(body, query)?;
    if let Some(filter) = body.pointer("/settings/data_filter").filter(|v| !v.is_null()) {
        let column = filter["column"].as_str().ok_or("Group variable is required")?;
        let value = filter.get("value").filter(|v| v.is_string() || v.is_number() || v.is_boolean()).ok_or("Invalid group value")?;
        let index = columns.iter().position(|c| c == column).ok_or("Group variable is not in the dataset")?;
        rows.retain(|row| row.get(index).is_some_and(|v| crate::grouping::equal(v, value)));
        if rows.is_empty() { return Err("The selected group has no observations".into()); }
    }
    let spec = spec(body, query)?;
    if body.pointer("/settings/weight_column").is_some_and(|v| !v.is_null()) { return Err("Observation weights are not yet supported for this analysis".into()); }
    if body.pointer("/settings/initial_weights").and_then(Value::as_str) == Some("individual") {
        let weights = body.pointer("/settings/individual_initial_weights").and_then(Value::as_object).ok_or("Provide individual starting weights")?;
        for block in crate::model::parse(&spec)?.blocks {
            if block.indicators.iter().any(|id| !weights.get(id).and_then(Value::as_f64).is_some_and(f64::is_finite)) || !block.indicators.iter().any(|id| weights[id].as_f64().unwrap_or(0.0) != 0.0) { return Err(format!("Provide finite initial weights with at least one nonzero weight for {}", block.id)); }
        }
    }
    if let Some(kind) = path.strip_prefix("/analysis/").filter(|kind| crate::structural_models::ANALYSES.contains(kind)) {
        let settings = body.get("settings").unwrap_or(&Value::Null);
        let options = body.get("options").unwrap_or(&Value::Null);
        let results = crate::structural_models::run(kind, &columns, &rows, &spec, settings, options)?;
        let dataset_hash=(kind=="gsca").then(||crate::python_json::spec_hash(&json!({"columns":columns,"rows":rows})));
        project(body, query)?.save_results(Results {
            results: results.clone(), spec, model_id: text(body, query, "model_id"),
            dataset_hash, dataset_id: dataset_id.as_str().map(str::to_owned), analysis_type: kind.replace('-', "_"),
            diagram_layout: body["diagram_layout"].clone(),
            params: json!({"settings":settings,"options":options}), ..Default::default()
        })?;
        return Ok(json!({"status":"success","results":results}));
    }
    if path == "/analysis/pca" || path == "/analysis/cbsem-pca" {
        let settings = body.get("settings").unwrap_or(&Value::Null);
        let (analysis_id, results) = if path.ends_with("cbsem-pca") {
            ("cbsem_pca", crate::pca::run_cbsem(&columns, &rows, &spec, settings)?)
        } else {
            ("pca", crate::pca::run_with_settings(&columns, &rows, &spec, settings)?)
        };
        project(body, query)?.save_results(Results { results: results.clone(), spec, model_id: text(body, query, "model_id"), dataset_id: dataset_id.as_str().map(str::to_owned), analysis_type: analysis_id.into(), diagram_layout:body["diagram_layout"].clone(), ..Default::default() })?;
        return Ok(json!({"status":"success","results":results}));
    }
    if matches!(path, "/analysis/cbsem-comparison" | "/analysis/cbsem-mga-comparison") {
        let store = project(body, query)?;
        let model_id = text(body, query, "model_id");
        let other_id = body.pointer("/options/other_model_id").and_then(Value::as_str).filter(|id| !id.is_empty()).ok_or("Choose a saved model to compare.")?;
        if model_id.as_deref() == Some(other_id) { return Err("Choose a different model to compare.".into()); }
        let other = store.load_model(Some(other_id))?;
        if other["spec"]["model_type"] != "CB-SEM" { return Err("Save the comparison model as a CB-SEM model first.".into()); }
        let mut results = crate::cbsem::compare(&columns, &rows, &spec, &other["spec"], body.get("settings").unwrap_or(&Value::Null),
            if path.ends_with("mga-comparison") { Some(body.pointer("/options/group_column").and_then(Value::as_str).ok_or("Choose a group variable.")?) } else { None })?;
        results["comparison_model_id"] = json!(other_id);
        let analysis_type = if path.ends_with("mga-comparison") { "cbsem_mga_comparison" } else { "cbsem_comparison" };
        store.save_results(Results { results:results.clone(), spec, model_id, dataset_id:dataset_id.as_str().map(str::to_owned), analysis_type:analysis_type.into(), diagram_layout:body["diagram_layout"].clone(), params:json!({"comparison_model_spec":other["spec"],"settings":body["settings"]}), ..Default::default() })?;
        return Ok(json!({"status":"success","results":results}));
    }
    if matches!(path, "/analysis/cbsem" | "/analysis/cbsem-bootstrap" | "/analysis/cbsem-mga" | "/analysis/cbsem-invariance") {
        let settings = body.get("settings").unwrap_or(&Value::Null);
        let (id, results) = if path.ends_with("bootstrap") {
            ("cbsem_bootstrap", crate::cbsem::bootstrap(&columns, &rows, &spec, settings, body.get("options").unwrap_or(&Value::Null))?)
        } else if matches!(path, "/analysis/cbsem-mga" | "/analysis/cbsem-invariance") {
            let invariance = path.ends_with("invariance");
            (if invariance { "cbsem_invariance" } else { "cbsem_mga" }, crate::cbsem::run_groups(&columns, &rows, &spec, settings, body.get("options").unwrap_or(&Value::Null), invariance)?)
        } else {
            ("cbsem", crate::cbsem::run(&columns, &rows, &spec, settings)?)
        };
        project(body, query)?.save_results(Results { results: results.clone(), spec, model_id: text(body, query, "model_id"), dataset_id: dataset_id.as_str().map(str::to_owned), analysis_type: id.into(), diagram_layout:body["diagram_layout"].clone(), params:json!({"settings":settings,"options":body["options"]}), ..Default::default() })?;
        return Ok(json!({"status":"success","results":results}));
    }
    if path == "/analysis/ordinal-pls" {
        let ordinal_columns: Vec<String> = serde_json::from_value(body.get("ordinal_columns").cloned().ok_or("Select ordinal indicator columns")?).map_err(|e| format!("Invalid ordinal indicator columns: {e}"))?;
        let results = crate::ordinal_pls::run(columns, rows, spec.clone(), body.get("settings").cloned().unwrap_or(Value::Null), ordinal_columns)?;
        project(body, query)?.save_results(Results { results: results.clone(), spec, model_id: text(body, query, "model_id"), dataset_id: dataset_id.as_str().map(str::to_owned), analysis_type: "ordinal_pls".into(), ..Default::default() })?;
        return Ok(json!({"status":"success","results":results}));
    }
    if path == "/analysis/ordinal-bootstrap" {
        let ordinal_columns:Vec<String> = serde_json::from_value(body.get("ordinal_columns").cloned().ok_or("Select ordinal indicator columns")?).map_err(|e| format!("Invalid ordinal indicator columns: {e}"))?;
        let options = serde_json::from_value(body.get("options").cloned().unwrap_or_else(|| json!({}))).map_err(|e| format!("Invalid ordinal bootstrap options: {e}"))?;
        let results = crate::ordinal_pls::bootstrap(columns,rows,spec.clone(),body.get("settings").cloned().unwrap_or(Value::Null),ordinal_columns,options)?;
        project(body, query)?.save_results(Results { results:results.clone(),spec,model_id:text(body,query,"model_id"),dataset_id:dataset_id.as_str().map(str::to_owned),analysis_type:"ordinal_bootstrap".into(),..Default::default() })?;
        return Ok(json!({"status":"success","results":results}));
    }
    if path == "/analysis/experimental-fimix" || path == "/analysis/experimental-pos" {
        let options = body.get("options").cloned().unwrap_or_else(|| json!({}));
        let settings = body.get("settings").cloned().unwrap_or(Value::Null);
        let (id, results) = if path.ends_with("fimix") {
            let options = serde_json::from_value(options).map_err(|e| format!("Invalid mixture options: {e}"))?;
            ("experimental_fimix", crate::fimix::run_model(columns, rows, spec.clone(), settings, options)?)
        } else {
            let options = serde_json::from_value(options).map_err(|e| format!("Invalid segmentation options: {e}"))?;
            ("experimental_pos", crate::pos::run_model(columns, rows, spec.clone(), settings, options)?)
        };
        project(body, query)?.save_results(Results { results: results.clone(), spec, model_id: text(body, query, "model_id"), dataset_id: dataset_id.as_str().map(str::to_owned), analysis_type: id.into(), ..Default::default() })?;
        return Ok(json!({"status":"success","results":results}));
    }
    let op = match path {
        "/analysis/mediation" => "mediation",
        "/analysis/ipma" => "ipma",
        "/analysis/hcm" => "hcm",
        "/analysis/nca" => "nca",
        "/analysis/predict" => "predict",
        "/analysis/blindfolding" => "blindfolding",
        "/analysis/otg" => "otg",
        "/analysis/mga" => "mga",
        "/analysis/micom" => "micom",
        "/analysis/cta" => "cta",
        "/analysis/copula" => "run_pipeline",
        _ => return Err(format!("Native analysis route not implemented: {path}")),
    };
    let mut request = body.clone();
    request["op"] = json!(op);
    request["columns"] = json!(columns);
    request["rows"] = json!(rows);
    request["spec"] = spec.clone();
    // The browser API keeps options flat for ergonomics, while the native
    // engine keeps each analysis' configuration in an explicit options type.
    // Copy the fields into that nested object before serde deserializes it.
    if op != "run_pipeline" {
        request["options"] = body.clone();
        request["settings"] = body.get("settings").cloned().unwrap_or_else(|| json!({}));
    }
    if op == "run_pipeline" {
        request["settings"] = json!({"gc":{"ecdf":"F4"}});
        if !request["spec"]["gaussian_copulas"].is_array() {
            request["spec"]["gaussian_copulas"] =
                json!([{ "source":body["candidate_predictor"],"target":body["target_construct"] }]);
        }
    }
    let request: crate::Request = serde_json::from_value(request).map_err(|e| e.to_string())?;
    let mut results = crate::evaluate(request)?;
    if results.is_object() {
        let mut run_settings = serde_json::Map::new();
        for key in ["seed", "n_boot", "n_permutations", "alpha", "k_folds", "repetitions", "cvpat_resamples", "antecedents", "use_unstandardized_scores", "estimate_intercept", "min_sample_size"] {
            if let Some(value) = body.get(key).filter(|v| !v.is_null()) { run_settings.insert(key.into(), value.clone()); }
        }
        if let Some(settings) = body.get("settings").filter(|v| v.is_object()) { run_settings.insert("model".into(), settings.clone()); }
        for key in ["parallel", "tails", "direction"] { if let Some(value) = body.get(key).filter(|v| !v.is_null()) { run_settings.insert(key.into(), value.clone()); } }
        results["run_settings"] = Value::Object(run_settings);
    }
    let store = project(body, query)?;
    store.save_results(Results {
        results: results.clone(),
        spec,
        model_id: text(body, query, "model_id"),
        dataset_id: dataset_id.as_str().map(str::to_owned),
        analysis_type: path.trim_start_matches("/analysis/").replace('-', "_"),
        ..Default::default()
    })?;
    Ok(json!({"status":"success","results":results}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_call(allow_dev_origin: bool, request: impl FnOnce(u16, &str) -> String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let session = Session { token: new_session_token(), port, allow_dev_origin, enforce_license: false };
        let text = request(port, &session.token);
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let worker = thread::spawn(move || handle(listener.accept().unwrap().0, &session).unwrap());
        client.write_all(text.as_bytes()).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        worker.join().unwrap();
        response
    }

    /// `extra` headers on an authorized GET /health with a correct Host.
    fn call(extra: &str) -> String {
        raw_call(false, |port, token| format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n{extra}\r\n"))
    }

    #[test]
    fn loopback_requests_enforce_browser_origin_and_body_limits() {
        let trusted = call("Origin: http://tauri.localhost\r\n");
        assert!(trusted.starts_with("HTTP/1.1 200"));
        assert!(trusted.contains("Access-Control-Allow-Origin: http://tauri.localhost"));
        assert!(call("Origin: tauri://localhost\r\n").starts_with("HTTP/1.1 200"));
        assert!(call("Origin: https://example.invalid\r\n").starts_with("HTTP/1.1 403"));
        assert!(call(&format!("Content-Length: {}\r\n", MAX_HTTP_BODY + 1)).starts_with("HTTP/1.1 413"));
        assert!(call("Content-Length: 0\r\nContent-Length: 0\r\n").starts_with("HTTP/1.1 400"));
    }

    #[test]
    fn session_token_is_required_and_compared_exactly() {
        let no_token = raw_call(false, |port, _| format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
        assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
        let wrong = raw_call(false, |port, token| {
            let mut bad = token.to_owned();
            bad.replace_range(0..1, if bad.starts_with('0') { "1" } else { "0" });
            format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {bad}\r\n\r\n")
        });
        assert!(wrong.starts_with("HTTP/1.1 401"));
        let prefix = raw_call(false, |port, token| format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n\r\n", &token[..10]));
        assert!(prefix.starts_with("HTTP/1.1 401"));
        let no_cors_get = raw_call(false, |port, _| format!(
            "GET /project/datasets?path=/tmp/x HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"));
        assert!(no_cors_get.starts_with("HTTP/1.1 401"));
        assert!(call("Authorization: Bearer x\r\n").starts_with("HTTP/1.1 400"), "duplicate authorization");
        assert_ne!(new_session_token(), new_session_token());
        assert_eq!(new_session_token().len(), 64);
    }

    #[test]
    fn host_header_must_name_this_loopback_listener() {
        let with_host = |host: String| raw_call(false, move |_, token| format!(
            "GET /health HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\r\n"));
        assert!(raw_call(false, |port, token| format!(
            "GET /health HTTP/1.1\r\nHost: localhost:{port}\r\nAuthorization: Bearer {token}\r\n\r\n")).starts_with("HTTP/1.1 200"));
        assert!(with_host("evil.example:80".into()).starts_with("HTTP/1.1 403"));
        assert!(with_host("127.0.0.1".into()).starts_with("HTTP/1.1 403"));
        assert!(with_host("127.0.0.1:1".into()).starts_with("HTTP/1.1 403"));
        let no_host = raw_call(false, |_, token| format!("GET /health HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n"));
        assert!(no_host.starts_with("HTTP/1.1 403"));
    }

    #[test]
    fn preflight_needs_no_token_but_runs_no_route() {
        let preflight = raw_call(false, |port, _| format!(
            "OPTIONS /workspace/create HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://tauri.localhost\r\n\r\n"));
        assert!(preflight.starts_with("HTTP/1.1 204"));
        assert!(preflight.contains("Access-Control-Allow-Headers: Content-Type, Authorization"));
        assert!(!preflight.contains("X-License-Token"));
    }

    #[test]
    fn dev_origin_only_when_shell_enables_it() {
        let dev = |allow| raw_call(allow, |port, token| format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nOrigin: http://localhost:5185\r\n\r\n"));
        assert!(dev(false).starts_with("HTTP/1.1 403"));
        assert!(dev(true).starts_with("HTTP/1.1 200"));
    }

    #[test]
    fn workspace_entries_cannot_escape_the_workspace_folder() {
        let folder = std::env::temp_dir().join(format!("statsem-ws-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        for good in ["Study.stsm", "Archive/Study.stsm", "a b-c_1.STSM"] {
            assert!(workspace_entry(&folder, good).is_ok(), "{good}");
        }
        for bad in ["../x.stsm", "/etc/passwd", "/tmp/x.stsm", "Archive/../../x.stsm", "sub/x.stsm",
            "x.txt", ".stsm", "x.pls", "C:x.stsm", "x.stsm:stream", "", "Archive/a/b.stsm", "./x.stsm"] {
            assert!(workspace_entry(&folder, bad).is_err(), "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/hosts", folder.join("link.stsm")).unwrap();
            assert!(workspace_entry(&folder, "link.stsm").is_err());
        }
        // A tampered workspace.json loses its escaping entries on load.
        fs::write(folder.join("workspace.json"), json!({"name":"W","projects":[
            {"path":"ok.stsm","name":"ok"},{"path":"../../victim.stsm","name":"bad"},{"path":"/etc/passwd","name":"bad"}],
            "archived_projects":[{"path":"Archive/old.stsm"},{"path":"Archive/../../x.stsm"}]}).to_string()).unwrap();
        let ws = workspace(&folder).unwrap();
        assert_eq!(ws["projects"].as_array().unwrap().len(), 1);
        assert_eq!(ws["archived_projects"].as_array().unwrap().len(), 1);
        // Deleting an unregistered file is refused and leaves the file alone.
        let outside = folder.join("outside.stsm");
        fs::write(&outside, b"keep").unwrap();
        let query = HashMap::from([
            ("folder_path".to_string(), folder.to_string_lossy().into_owned()),
            ("project_filename".to_string(), "outside.stsm".to_string()),
        ]);
        assert!(workspace_remove(&query, &json!({}), true).is_err());
        assert!(outside.exists());
        assert!(!folder.join(".workspace.json.tmp").exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn study_file_names_avoid_windows_device_names() {
        assert_eq!(safe_name("CON"), "CON_");
        assert_eq!(safe_name("com1"), "com1_");
        assert_eq!(safe_name("Console"), "Console");
        assert_eq!(safe_name("../../x"), "______x");
        assert_eq!(safe_name("   "), "Untitled study");
        assert_eq!(safe_name(&"a".repeat(300)).len(), 120);
    }

    #[test]
    fn malformed_json_body_is_rejected() {
        let response = raw_call(false, |port, token| format!(
            "POST /power/plan HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: 5\r\n\r\n{{bad\n"));
        assert!(response.starts_with("HTTP/1.1 400"));
        assert!(response.contains("not valid JSON"));
    }

    #[test]
    fn study_planner_and_distribution_routes_return_results() {
        let query=HashMap::new();
        let plan=route("POST","/power/plan",&query,json!({"test":"independent_t","effect_size":0.5,"alpha":0.05,"power":0.8})).unwrap();
        assert_eq!(plan["sample_size"],128);
        let post=route("POST","/power/plan",&query,json!({"analysis_type":"post_hoc","test":"independent_t","sample_size":64,"group_1":32,"group_2":32,"effect_size":0.5,"alpha":0.05})).unwrap();
        assert!((post["achieved_power"].as_f64().unwrap()-0.5036381673680052).abs()<1e-7);
        assert!(plan["curve"].as_array().is_some_and(|v|v.len()>1));
        let distribution=route("POST","/dataset/statistics",&query,json!({"test":"normality","values":[1,2,3,4,5,6,7,20]})).unwrap();
        assert!(distribution["shapiro_wilk"]["p_value"].is_number());
        assert!(distribution["lilliefors"]["p_value"].is_number());
    }

    #[test]
    fn structural_routes_use_saved_datasets_and_keep_distinct_reports() {
        let base = std::env::temp_dir().join(format!("statsem-structural-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("study.stsm");
        let store = Store::new(&path);
        store.create("Structural models").unwrap();
        let mut rng = crate::rng::Pcg64::from_optional_seed(Some(44)).unwrap();
        let rows = (0..180).map(|_| {
            let x = rng.normal();
            let y = 0.8*x+rng.normal();
            let binary = u8::from(0.6*x+rng.normal()>0.0);
            vec![json!(x),json!(y),json!(binary)]
        }).collect();
        store.save_dataset(Dataset { id:Some("data".into()),columns:vec!["x".into(),"y".into(),"binary".into()],rows,..Default::default() }).unwrap();
        for &kind in crate::structural_models::ANALYSES {
            let family = if kind.starts_with("gsca") {"GSCA"} else if kind.starts_with("path-") {"Path Analysis"} else {"Regression"};
            let outcome=if kind=="logistic-regression" {"binary"} else {"y"};
            let spec=json!({"model_type":family,"dataset_id":"data","constructs":[{"id":"x","indicators":["x"]},{"id":"y","indicators":[outcome]}],"paths":[{"from":"x","to":"y"}]});
            store.save_model(&spec,&json!({"nodes":[]}),Some(family)).unwrap();
            let body=json!({"project_path":path,"dataset_id":"data","model_id":family,"diagram_layout":{"nodes":[]},"options":{"samples":100,"seed":42}});
            let output=route("POST",&format!("/analysis/{kind}"),&HashMap::new(),body).unwrap_or_else(|error|panic!("{kind}: {error}"));
            let saved=store.load_results("pls",Some(family),Some(&kind.replace('-', "_"))).unwrap();
            assert_eq!(saved["results"],output["results"]);
            assert_eq!(saved["spec"],spec);
            assert_eq!(saved["diagram_layout"]["nodes"],json!([]));
            assert_eq!(saved["stale"],false);
        }
        let scores=route("POST","/project/save-gsca-score-dataset",&HashMap::new(),json!({"project_path":path,"model_id":"GSCA"})).unwrap();
        assert_eq!(scores["rows"].as_array().unwrap().len(),180);
        assert_eq!(scores["columns"][3],"Source row");
        assert_eq!(scores["rows"][179][3],180);
        let derived=store.dataset(scores["dataset_id"].as_str()).unwrap();
        assert_eq!(derived["parent_id"],"data");
        assert_eq!(store.list_analysis_types(Some("Regression")).unwrap().len(),5);
        assert_eq!(store.list_analysis_types(Some("GSCA")).unwrap().len(),2);
        assert_eq!(store.list_analysis_types(Some("Path Analysis")).unwrap().len(),2);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn cbsem_routes_use_project_data_and_persist_distinct_analyses() {
        let base = std::env::temp_dir().join(format!("statsem-cbsem-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("model.stsm");
        let store = Store::new(&path);
        store.create("CB-SEM validation").unwrap();
        let mut rng = crate::rng::Pcg64::from_optional_seed(Some(22)).unwrap();
        let cols: Vec<_> = ["a1", "a2", "a3", "b1", "b2", "b3", "c1", "c2", "c3", "group"].into_iter().map(str::to_owned).collect();
        let rows = (0..500).map(|i| {
            let a=rng.normal();
            let b=rng.normal()+0.25*a;
            let c=rng.normal()+0.3*a+0.45*b;
            let mut row: Vec<_> = [a,b,c].into_iter().flat_map(|f| [f, f*0.8, f*1.2])
                .map(|value| json!(value+0.5*rng.normal())).collect();
            row.push(json!(i % 2));
            row
        }).collect();
        store.save_dataset(Dataset { id:Some("data".into()), name:"Simulated".into(), columns:cols, rows, ..Default::default() }).unwrap();
        let cfa = json!({"model_type":"CB-SEM","constructs":[{"id":"A","indicators":["a1","a2","a3"]},
            {"id":"B","indicators":["b1","b2","b3"]},{"id":"C","indicators":["c1","c2","c3"]}]});
        let mut sem = cfa.clone();
        sem["paths"]=json!([{"from":"A","to":"C"},{"from":"B","to":"C"}]);
        let mut reduced = sem.clone();
        reduced["paths"].as_array_mut().unwrap().pop();
        store.save_model(&reduced, &Value::Null, Some("other")).unwrap();
        let query = HashMap::new();
        for (url,id,model) in [
            ("cbsem","cbsem",&sem),("cbsem-bootstrap","cbsem_bootstrap",&sem),
            ("cbsem-invariance","cbsem_invariance",&cfa),("cbsem-mga","cbsem_mga",&sem),
            ("cbsem-pca","cbsem_pca",&sem),("cbsem-comparison","cbsem_comparison",&sem),
            ("cbsem-mga-comparison","cbsem_mga_comparison",&sem),
        ] {
            let body = json!({"project_path":path,"model_id":"default","dataset_id":"data","spec":model,
                "diagram_layout":{"nodes":[]},"options":{"group_column":"group","samples":100,"seed":91,"other_model_id":"other"}});
            let response = analysis(&format!("/analysis/{url}"), &body, &query).unwrap_or_else(|err| panic!("{url}: {err}"));
            let saved = store.load_results("pls", Some("default"), Some(id)).unwrap();
            assert_eq!(saved["results"],response["results"],"{id}");
            assert_eq!(saved["dataset_id"],"data");
            assert_eq!(saved["diagram_layout"]["nodes"],json!([]));
        }
        assert_eq!(store.list_analysis_types(Some("default")).unwrap().len(),7);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn pca_analysis_is_saved_as_a_distinct_result() {
        let base = std::env::temp_dir().join(format!("statsem-pca-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("model.stsm");
        let store = Store::new(&path);
        store.create("Test").unwrap();
        let body = json!({"project_path":path,"model_id":"default","columns":["x","y"],"rows":[[1,2],[2,4],[3,6],[4,8]],"spec":{"constructs":[{"id":"A","name":"Alpha","indicators":["x","y"]}],"paths":[]}});
        let output = analysis("/analysis/pca", &body, &HashMap::new()).unwrap();
        assert_eq!(output["results"]["constructs"][0]["n_samples"], 4);
        assert!(store.list_analysis_types(Some("default")).unwrap().contains(&"pca".to_string()));
        let saved = store.load_results("pls", Some("default"), Some("pca")).unwrap();
        assert_eq!(saved["results"]["method"], "standardized_pca");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn ordinal_pls_endpoint_saves_restricted_results() {
        let base = std::env::temp_dir().join(format!("statsem-ordinal-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("model.stsm");
        let store = Store::new(&path); store.create("Test").unwrap();
        let mut rows = Vec::new();
        for (a,b,n) in [(0,0,30),(0,1,20),(1,0,20),(1,1,30)] { for _ in 0..n { rows.push(json!([a,b])); } }
        let mut body = json!({"project_path":path,"model_id":"default","columns":["x","y"],"rows":rows,"spec":{"constructs":[{"id":"A","indicators":["x"]},{"id":"B","indicators":["y"]}],"paths":[{"from":"A","to":"B"}]},"settings":{"missing_treatment":"listwise"},"ordinal_columns":["x","y"]});
        let output = analysis("/analysis/ordinal-pls", &body, &HashMap::new()).unwrap();
        assert_eq!(output["results"]["n_samples"], 100);
        let saved = store.load_results("pls", Some("default"), Some("ordinal_pls")).unwrap();
        assert_eq!(saved["results"]["algorithm"], "ordinal_pls");
        body["options"] = json!({"samples":20,"seed":42});
        let boot = analysis("/analysis/ordinal-bootstrap", &body, &HashMap::new()).unwrap();
        assert!(boot["results"]["actual_samples"].as_u64().unwrap()>=16);
        let saved = store.load_results("pls", Some("default"), Some("ordinal_bootstrap")).unwrap();
        assert_eq!(saved["results"]["algorithm"],"ordinal_pls_percentile_bootstrap");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn experimental_segmentation_endpoints_save_distinct_results() {
        let base=std::env::temp_dir().join(format!("statsem-segments-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap(); let path=base.join("model.stsm");
        let store=Store::new(&path); store.create("Test").unwrap();
        let rows:Vec<_>=(0..30).map(|i| { let x=(i/2) as f64; let y=(if i%2==0 {x} else {-x})+0.1*(i as f64*0.7).sin(); json!([x,y]) }).collect();
        let mut body=json!({"project_path":path,"model_id":"default","columns":["x","y"],"rows":rows,"spec":{"constructs":[{"id":"X","indicators":["x"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"}]},"settings":{"missing_treatment":"none"},"options":{"segments":1,"starts":1}});
        let fimix=analysis("/analysis/experimental-fimix",&body,&HashMap::new()).unwrap();
        assert_eq!(fimix["results"]["algorithm"],"experimental_fixed_score_structural_mixture");
        body["options"]=json!({"segments":2,"starts":1,"min_segment_size":6,"max_moves":2,"max_evaluations":20});
        let pos=analysis("/analysis/experimental-pos",&body,&HashMap::new()).unwrap();
        assert_eq!(pos["results"]["algorithm"],"experimental_pls_r2_partition");
        let analyses=store.list_analysis_types(Some("default")).unwrap();
        assert!(analyses.contains(&"experimental_fimix".to_string()) && analyses.contains(&"experimental_pos".to_string()));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn result_lookup_keeps_base_and_analysis_results_separate() {
        let base = std::env::temp_dir().join(format!("statsem-results-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("model.stsm");
        let store = Store::new(&path);
        store.create("Test").unwrap();
        store.save_results(Results { results: json!({"kind":"base"}), ..Default::default() }).unwrap();
        store.save_results(Results { analysis_type: "predict".into(), results: json!({"kind":"prediction"}), ..Default::default() }).unwrap();
        let mut query = HashMap::new();
        query.insert("path".into(), path.to_string_lossy().into_owned());
        let base_result = route("GET", "/project/load-results", &query, json!({})).unwrap();
        assert_eq!(base_result["results"]["kind"], "base");
        let list = route("GET", "/project/analysis-list", &query, json!({})).unwrap();
        assert_eq!(list["analyses"], json!(["predict", "pls"]));
        query.insert("analysis_type".into(), "predict".into());
        let prediction = route("GET", "/project/load-results", &query, json!({})).unwrap();
        assert_eq!(prediction["results"]["kind"], "prediction");
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn bootstrap_creates_the_matching_pls_result_when_run_first() {
        let base = std::env::temp_dir().join(format!("statsem-bootstrap-save-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("model.stsm");
        let store = Store::new(&path);
        store.create("Test").unwrap();
        let columns = vec!["a1", "a2", "a3", "b1", "b2", "b3"];
        let rows: Vec<Vec<f64>> = (0..48).map(|i| {
            let x = i as f64 * 0.13 - 3.0;
            let noise = (i as f64 * 1.7).sin();
            let y = 0.6 * x + 0.4 * noise;
            vec![x + 0.1 * noise, x - 0.2 * noise, 0.9 * x + 0.07 * noise,
                 y + 0.1 * noise, y - 0.08 * noise, 1.1 * y + 0.03 * noise]
        }).collect();
        let spec = json!({
            "constructs": [
                {"id":"A","name":"A","type":"reflective","indicators":["a1","a2","a3"]},
                {"id":"B","name":"B","type":"reflective","indicators":["b1","b2","b3"]}
            ],
            "indicators": columns.iter().map(|id| json!({"id":id,"column":id})).collect::<Vec<_>>(),
            "paths":[{"from":"A","to":"B"}]
        });
        for consistent in [false, true] {
            let body = json!({"project_path":path,"columns":columns,"rows":rows,"spec":spec,"consistent":consistent,"n_boot":8,"mode":"basic","parallel":false,"include_raw_samples":false,"include_histograms":true});
            let started = bootstrap_start(&body, &HashMap::new()).unwrap();
            let job_id = started["job_id"].as_str().unwrap();
            let deadline = Instant::now() + std::time::Duration::from_secs(20);
            loop {
                let status = bootstrap_status(job_id).unwrap();
                if status["status"] == "completed" { break; }
                assert_ne!(status["status"], "failed", "{status}");
                assert!(Instant::now() < deadline, "bootstrap timed out: {status}");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let kind = if consistent { "_saved_consistent_pls" } else { "pls" };
            let saved = store.load_results("pls", Some("default"), Some(kind)).unwrap();
            assert!(saved["results"]["bootstrap"].is_object(), "{saved}");
            assert!(saved["results"]["bootstrap"]["parameter_summary"].is_object());
            let histogram = saved["results"]["bootstrap"]["histograms"]["path:A->B"]["counts"].as_array().unwrap();
            assert_eq!(histogram.iter().map(|v|v.as_u64().unwrap()).sum::<u64>(), 8);
            assert!(saved["results"]["bootstrap"].get("samples_dict").is_none());
            assert!(saved["results"]["bootstrap"].get("samples_matrix").is_none());
            assert_eq!(saved["results"]["is_consistent"] == true, consistent);
        }
        assert!(!store.load_results("pls", Some("default"), Some("pls")).unwrap()["results"]["bootstrap"].is_null());
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn run_pls_uses_consistent_estimation_when_requested() {
        let base = std::env::temp_dir().join(format!("statsem-consistent-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let path = base.join("model.stsm");
        Store::new(&path).create("Test").unwrap();
        let columns = vec!["a1", "a2", "a3", "b1", "b2", "b3"];
        let rows: Vec<Vec<f64>> = (0..48).map(|i| {
            let x = i as f64 * 0.13 - 3.0;
            let noise = (i as f64 * 1.7).sin();
            let y = 0.6 * x + 0.4 * noise;
            vec![x + 0.1 * noise, x - 0.2 * noise, 0.9 * x + 0.07 * noise,
                 y + 0.1 * noise, y - 0.08 * noise, 1.1 * y + 0.03 * noise]
        }).collect();
        let spec = json!({
            "constructs": [
                {"id":"A","name":"A","type":"reflective","indicators":["a1","a2","a3"]},
                {"id":"B","name":"B","type":"reflective","indicators":["b1","b2","b3"]}
            ],
            "indicators": columns.iter().map(|id| json!({"id":id,"column":id})).collect::<Vec<_>>(),
            "paths":[{"from":"A","to":"B"}]
        });
        let mut body = json!({"project_path":path,"columns":columns,"rows":rows,"spec":spec});
        let standard = run_pls(&body, &HashMap::new()).unwrap();
        assert_ne!(standard["results"]["is_consistent"], true);
        body["columns"].as_array_mut().unwrap().push(json!("group"));
        for (i, row) in body["rows"].as_array_mut().unwrap().iter_mut().enumerate() {
            row.as_array_mut().unwrap().push(json!(if i < 24 { 1 } else { 2 }));
        }
        body["settings"] = json!({"data_filter":{"column":"group","value":2}});
        let group = run_pls(&body, &HashMap::new()).unwrap();
        assert_eq!(group["results"]["n_samples"], 24);
        assert_eq!(group["results"]["settings"]["data_filter"]["value"], 2);
        body["settings"] = json!({"initial_weights":"individual", "individual_initial_weights":{"a1":1,"a2":2,"a3":1,"b1":1,"b2":1,"b3":1}});
        let weighted = run_pls(&body, &HashMap::new()).unwrap();
        assert_eq!(weighted["results"]["settings"]["individual_initial_weights"]["a2"], 2);
        body["k_folds"] = json!(4);
        body["repetitions"] = json!(1);
        body["cvpat_resamples"] = json!(10);
        let prediction = analysis("/analysis/predict", &body, &HashMap::new()).unwrap();
        assert_eq!(prediction["results"]["run_settings"]["model"]["individual_initial_weights"]["a2"], 2);
        body["settings"]["individual_initial_weights"]["a2"] = Value::Null;
        assert!(run_pls(&body, &HashMap::new()).is_err());
        assert!(analysis("/analysis/predict", &body, &HashMap::new()).is_err());
        body["settings"] = json!({"weight_column":"group"});
        let weighted = run_pls(&body, &HashMap::new()).unwrap();
        assert_eq!(weighted["results"]["settings"]["weight_column"], "group");
        body["rows"][0][6] = json!(0);
        assert!(run_pls(&body, &HashMap::new()).unwrap_err().contains("weights"));
        body["rows"][0][0] = Value::Null;
        body["settings"] = json!({"inner_weighting":"factor", "missing_treatment":"listwise", "max_iter":200, "tolerance":1e-6});
        let configured = run_pls(&body, &HashMap::new()).unwrap();
        assert_eq!(configured["results"]["settings"]["inner_weighting"], "factor");
        assert_eq!(configured["results"]["settings"]["missing_treatment"], "listwise");
        assert_eq!(configured["results"]["n_samples"], 47);
        body["settings"]["missing_treatment"] = json!("none");
        assert!(run_pls(&body, &HashMap::new()).unwrap_err().contains("Missing values"));
        body["settings"]["missing_treatment"] = json!("pairwise");
        assert!(run_pls(&body, &HashMap::new()).is_err());
        body["settings"] = json!({});
        body["consistent"] = json!(true);
        let saved_standard = Store::new(&path).load_results("pls", Some("default"), Some("pls")).unwrap();
        let consistent = run_pls(&body, &HashMap::new()).unwrap();
        assert_eq!(consistent["results"]["is_consistent"], true);
        assert!(consistent["results"]["structural"]["path_coefficients"]["B"]["A"].is_number());
        let store = Store::new(&path);
        assert_eq!(store.load_results("pls", Some("default"), Some("pls")).unwrap()["results"], saved_standard["results"]);
        assert_eq!(store.load_results("pls", Some("default"), Some("_saved_consistent_pls")).unwrap()["results"]["is_consistent"], true);
        let calculations = store.list_analysis_types(Some("default")).unwrap();
        assert!(calculations.contains(&"pls".to_string()));
        assert!(calculations.contains(&"_saved_consistent_pls".to_string()));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn health_and_workspace_routes_return_canonical_paths() {
        let query = HashMap::new();
        let health = route("GET", "/health", &query, json!({})).unwrap();
        assert_eq!(health["status"], "ok");
        assert!(health["home_dir"].as_str().is_some_and(|s| !s.is_empty()));

        let base = std::env::temp_dir().join(format!("statsem-srv-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        let ws_path = base.join("ws_one");
        let mut create_query = HashMap::new();
        create_query.insert("folder_path".into(), ws_path.to_string_lossy().into_owned());
        create_query.insert("name".into(), "ws_one".into());
        let created = route("POST", "/workspace/create", &create_query, json!({})).unwrap();
        let canon_ws = canonicalize_or_normalize(&ws_path);
        assert_eq!(
            created["path"].as_str().unwrap(),
            canon_ws.to_string_lossy().as_ref()
        );

        let mut add_query = HashMap::new();
        add_query.insert("folder_path".into(), ws_path.to_string_lossy().into_owned());
        add_query.insert("project_name".into(), "StudyOne".into());
        let added = route("POST", "/workspace/add-project", &add_query, json!({})).unwrap();
        assert_eq!(
            added["project_path"].as_str().unwrap(),
            canon_ws.join("StudyOne.stsm").to_string_lossy().as_ref()
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn analyses_need_a_license_but_saving_and_exporting_do_not() {
        for free in ["/", "/health", "/workspace/open", "/workspace/export-zip", "/project/open",
            "/project/save-model", "/project/load-results", "/project/export-zip", "/project/bootstrap-status"] {
            assert!(!requires_license(free), "{free} should stay available");
        }
        for paid in ["/analysis/pls", "/analysis/cbsem", "/project/run-pls", "/project/bootstrap-start",
            "/power/calculate", "/power/table", "/mga/run", "/data/derive", "/dataset/statistics",
            "/model/validate", "/project/dataset-statistics", "/project/save-gsca-score-dataset",
            "/project/", "/project/open/../run-pls", "/something-new"] {
            assert!(requires_license(paid), "{paid} should need a license");
        }
    }

    #[test]
    fn license_deadline_ignores_clock_changes() {
        let now = crate::license_token::unix_now();
        let left = |deadline: std::time::Instant| deadline.saturating_duration_since(std::time::Instant::now()).as_secs();
        // Normal: time left by the wall clock.
        assert!((3598..=3600).contains(&left(monotonic_deadline(now + 3600, now - 60))));
        // Clock set back a day after issuing: the license still only lasts
        // valid_until - issued_at, not a day longer.
        assert!((3598..=3600).contains(&left(monotonic_deadline(now + 86_400 + 3600, now + 86_400))));
        // Already over.
        assert_eq!(left(monotonic_deadline(now - 1, now - 100)), 0);
    }

    #[test]
    fn license_lines_unlock_and_lock_the_engine() {
        use crate::license_token::{test_support, unix_now};
        let key = test_support::test_public_key();
        let now = unix_now();

        // Locked by default: analyses answer 402 with CORS so the UI can read it.
        apply_license_line("LICENSE -", &key);
        let locked = raw_call_enforcing(|port, token| format!(
            "POST /analysis/pls HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: tauri://localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: 2\r\n\r\n{{}}"));
        assert!(locked.starts_with("HTTP/1.1 402"), "{locked}");
        assert!(locked.contains("subscription_required"));
        assert!(locked.contains("Access-Control-Allow-Origin: tauri://localhost"));
        // Saving still works while locked.
        let health = raw_call_enforcing(|port, token| format!(
            "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n\r\n"));
        assert!(health.starts_with("HTTP/1.1 200"), "{health}");

        // A valid license unlocks.
        assert!(apply_license_line(&format!("LICENSE {}\n", test_support::sign(&test_support::claims(now))), &key));
        assert!(license_active());

        // Forged, expired and future-dated licenses lock again.
        apply_license_line("LICENSE not-a-license", &key);
        assert!(!license_active());
        let mut expired = test_support::claims(now - 10 * 86_400);
        expired.valid_until = now - 1;
        apply_license_line(&format!("LICENSE {}", test_support::sign(&expired)), &key);
        assert!(!license_active());
        apply_license_line(&format!("LICENSE {}", test_support::sign(&test_support::claims(now + 86_400))), &key);
        assert!(!license_active(), "issued in the future = clock set back");

        apply_license_line(&format!("LICENSE {}", test_support::sign(&test_support::claims(now))), &key);
        assert!(license_active());
        apply_license_line("LICENSE -", &key);
        assert!(!license_active());
        assert!(!apply_license_line("HELLO", &key));
    }

    fn raw_call_enforcing(request: impl FnOnce(u16, &str) -> String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let session = Session { token: new_session_token(), port, allow_dev_origin: false, enforce_license: true };
        let text = request(port, &session.token);
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        client.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let worker = thread::spawn(move || handle(listener.accept().unwrap().0, &session).unwrap());
        client.write_all(text.as_bytes()).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        worker.join().unwrap();
        response
    }
}
