# Phase 0 · Security Hardening Plan (pre-public-beta)

**Status:** Complete · 15 Dec 2026 (owner actions and Windows-machine checks listed under P0-8 and P0-10)
**Scope:** Native backend sidecar (`backend-rust/src/server.rs`, `project_store.rs`, file parsers), Tauri shell (`src-tauri/`), frontend transport (`frontend/src/utils/api.ts`), dependencies, release build.
**Out of scope:** Licensing (disabled), numerical accuracy (Phase 1), UI (Phase 2), performance (Phase 3).

## Threat model

StatSEM is local-first. The realistic attackers for a desktop beta are:

| ID | Attacker | Vector |
| --- | --- | --- |
| T1 | A malicious website open in the user's browser | Requests to `127.0.0.1:<port>` (CSRF, no-cors GETs, port scanning, DNS rebinding) |
| T2 | Another unprivileged local process or user account | Direct HTTP calls to the loopback API without any browser |
| T3 | A malicious shared file | Crafted `.csv/.xlsx/.xls/.sav`, project `.sqlite`, `workspace.json` or snapshot from a colleague or the internet |
| T4 | Content inside the webview | XSS through dataset/variable/model names rendered in UI or HTML reports, escalating to Tauri APIs |
| T5 | Supply chain | Vulnerable or malicious crates/npm packages, unsigned binaries |

Assets: the user's files (read, write, delete anywhere the user can), research data confidentiality, app availability.

## Findings from initial review (code-confirmed)

| # | Severity | Finding | Location |
| --- | --- | --- | --- |
| F1 | **High** | No authentication on the API. The Origin check only rejects *bad* origins; a request **without** an `Origin` header is accepted. Any local process (T2), and browser requests that omit Origin (e.g. no-cors `GET` via `<img>`/`<script>`), reach every route. | `server.rs:86-115` |
| F2 | **High** | API takes arbitrary absolute filesystem paths (`folder_path`, `path`, `project_path`) and performs create/write/delete/archive. Combined with F1 this is arbitrary file write/delete within user permissions. | `server.rs:194-210, 299-345, 556-670` |
| F3 | Medium | `Host` header not validated (DNS-rebinding hardening missing; currently mitigated only by the Origin check). | `server.rs` |
| F4 | Medium | Webview CSP disabled (`"csp": null`). Any XSS (T4) runs with full Tauri capabilities. | `tauri.conf.json:29` |
| F5 | Medium | Broad Tauri capabilities: `fs:default` + `fs:allow-write-file` with no scope, `global-shortcut:default`, on all windows (`"*"`). | `capabilities/default.json` |
| F6 | Medium | Unbounded thread-per-connection; 256 MiB body limit per request; 30 s timeouts allow slow-loris style exhaustion and memory blow-up (T1/T2 DoS). | `server.rs:47-58` |
| F7 | Low | Malformed JSON body silently becomes `{"_raw": ...}` instead of 400. | `server.rs:125-130` |
| F8 | Low | Frontend default `API_BASE` hardcodes port 8721 while the sidecar uses a dynamic port; confirm the fallback cannot target a foreign service. | `api.ts:9` |
| F9 | Info | `open_external` scheme allowlist is reasonable (http/https/mailto, no control chars). Keep; add tests. | `external_url.rs` |

## Work items

Each item lists the change, then the acceptance test. Items are ordered by risk reduction per effort.

### P0-1 · Per-launch secret token (fixes F1, most of F2/T1/T2) — ✅ done 15 Dec

> Implemented: the engine generates the token (UUID v4 ×2, OS CSPRNG) and sends it to the shell over the private stdout pipe (simpler than env and equally private); shell exposes `backend_session`; `apiFetch` attaches `Authorization: Bearer`. Unused WebSocket progress client, browser fallbacks and the backend `/system/open-url` route removed.

1. Tauri shell generates a 256-bit random token at launch (OS CSPRNG) and passes it to the sidecar via an **environment variable or stdin**, never argv (argv is visible in `ps`).
2. Sidecar requires `Authorization: Bearer <token>` (or `X-StatSEM-Token`) on **every** route except `OPTIONS` preflight; constant-time comparison; 401 otherwise. `/health` also requires it (prevents port discovery/fingerprinting).
3. Frontend obtains the token through a Tauri command (`get_backend_session`) returning `{port, token}`; token kept in memory only, never in localStorage, logs or reports.
4. Browser-only transport is removed: the only supported runtime is the Tauri desktop app (`npx tauri dev` / release builds). Delete the hardcoded `API_BASE` fallback and browser `fetch` path for `open-url`.
5. Remove `X-License-Token` from allowed headers until licensing ships.
- **Accept:** requests without/with wrong token → 401 (unit test in `server.rs` tests); `ps aux` shows no token; app works end to end.

### P0-2 · Strict request validation (F3, F7, T1) — ✅ done 15 Dec

> Implemented: exact Host check, duplicate-header rejection, dev origin only when the shell sets `STATSEM_ALLOW_DEV_ORIGIN=1` (debug builds), preflight answered without running routes, malformed JSON → 400. Item 4 (Content-Type) dropped: the mandatory `Authorization` header already forces a CORS preflight, so it adds nothing. Item 3 (GET routes never mutate) folds into P0-3's route inventory.

1. Require `Host` to be exactly `127.0.0.1:<port>` or `localhost:<port>`; else 421/403.
2. If `Origin` is present it must be in the allowlist: `tauri://localhost` (macOS/Linux), `http://tauri.localhost` (Windows WebView2), and `http://localhost:5185` only in debug builds (Vite dev server used by `tauri dev`).
3. Reject state-changing methods on `GET` routes; confirm every mutating route is `POST/PATCH` only (audit the route table) so no-cors GETs cannot mutate.
4. Require `Content-Type: application/json` on POST/PATCH (forces CORS preflight from browsers).
5. Malformed JSON → 400, remove the `_raw` fallback (check no route depends on it first).
- **Accept:** table-driven tests for each rejection case.

### P0-3 · Filesystem path policy (F2, T3) — ✅ done 15 Dec

> Implemented: `workspace_entry` accepts only `<name>.stsm` or `Archive/<name>.stsm` inside the workspace (no absolute, `..`, drive/stream `:`, or symlinks); tampered entries are dropped when `workspace.json` loads; delete/archive/restore act only on registered entries and refuse to overwrite; `workspace.json` written atomically; study file names avoid Windows device names and are capped at 120 chars. User-chosen workspace/study locations remain unrestricted by design (the session token is the guard). Remaining: legacy `~` migration review, Windows UNC/case tests on a Windows machine.

1. Inventory every route that accepts a path and classify: read, create, write, delete.
2. Canonicalize paths and reject: relative paths, `..` after normalization, symlinks escaping the target, device/UNC paths on Windows, system directories.
3. Destructive operations (`delete-project`, `delete-archived-project`, archive moves) only act on paths that are (a) registered in the opened `workspace.json` and (b) inside that workspace folder, and only on files with the StatSEM project extension. Never recursive-delete an arbitrary directory.
4. Workspace-relative entries inside `workspace.json` (`projects[].path`) must resolve inside the workspace folder (prevents a malicious shared workspace from pointing at `~/.ssh`).
5. Write files atomically (temp file + rename) to avoid corruption on crash.
- **Accept:** tests for traversal (`../`), absolute escape, symlink escape, malicious `workspace.json`; delete of unregistered path refused.

### P0-4 · Untrusted file parsing (T3) — ✅ done 15 Dec

> Implemented: dataset parsing moved into the engine (`dataset_import.rs`: CSV/TXT, Excel/ODS via calamine, own SPSS .sav/.zsav reader validated against ReadStat); size/cell/column limits; route and spreadsheet-library panics contained; `trusted_schema=OFF`; formula-injection-safe CSV in every exporter; cargo-fuzz targets with seed corpora (`backend-rust/fuzz`). Study/project JSON parsing is covered by serde_json's recursion limit.

1. Fuzz the importers (`cargo fuzz` or proptest) for CSV/TXT, XLSX/XLS (calamine), SAV, and project/snapshot JSON: target no panic, no unbounded allocation, no hang.
2. Limits: max file size (e.g. 500 MB), max rows × columns, max cell length, max sheets, zip-bomb guard for XLSX (decompressed size and ratio), recursion/depth limit for JSON.
3. Panics in a handler must not kill the sidecar: wrap `route` in `catch_unwind`, return 500, log.
4. SQLite project files: open with safe settings (no extension loading, `trusted_schema=OFF`), check schema version, reject unknown/corrupt files with a clear message.
5. CSV formula injection: when **exporting** to CSV/XLSX, prefix cells starting with `= + - @ \t \r` (only text cells, not numbers).
- **Accept:** fuzzers run ≥30 min per target with zero crashes; corpus committed; export test for formula escaping.

### P0-5 · Webview hardening (F4, F5, T4) — ✅ done 15 Dec

> Implemented: strict CSP (+ dev-only `devCsp`), local fonts (no Google Fonts), inline shim moved to a module, capabilities scoped to `main` without `fs:default`/global-shortcut, external links forced to the system browser, canvas popup XSS fixed. Devtools are already off in release builds (no `devtools` feature).

1. Set a strict CSP: `default-src 'self'; connect-src 'self' http://127.0.0.1:*; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'` (tighten after checking what KaTeX/canvas/charts need); no `unsafe-eval`.
2. Grep the frontend for `dangerouslySetInnerHTML`, `innerHTML`, `eval`, `new Function`, `document.write`; sanitize or remove. Ensure user-provided names are escaped in HTML/PDF/Word report generation.
3. Capabilities: remove unused permissions (`global-shortcut` if unused); scope `fs` to user-chosen paths via dialog or remove `fs` entirely if all file IO goes through the sidecar; restrict to the `main` window label.
4. Disable devtools in release builds; ensure navigation to external URLs opens the system browser and never loads inside the webview.
- **Accept:** CSP violations = 0 during a full manual walkthrough; XSS test with dataset/variable named `<img src=x onerror=alert(1)>` in UI and every report format.

### P0-6 · Resource limits / DoS (F6) — ✅ done 15 Dec

> Implemented: max 64 concurrent connections (503 beyond, frontend retries with backoff), 10 s header timeout before authorization, finished bootstrap jobs released after 15 min. Load test: 1,000 idle sockets → excess refused, engine responsive immediately after. Concurrent heavy-calculation caps moved to Phase 3 (performance/RAM).

1. Replace unbounded `thread::spawn` with a bounded pool (e.g. 16 workers) plus a separate queue for long calculations; reject with 503 when full.
2. Lower header read timeout (5 s) while keeping long calculation responses alive; per-route body limits (256 MiB only for dataset upload, 1–10 MiB elsewhere).
3. Cap concurrent heavy calculations (bootstrap/permutation) to avoid RAM exhaustion; ensure cancellation frees memory.
- **Accept:** a load test with 1,000 idle connections and oversized bodies keeps the app responsive.

### P0-7 · Sidecar process lifecycle — ✅ done 15 Dec

> Implemented: the shell holds a stdin pipe (`STATSEM_EXIT_WITH_PARENT=1`); the engine exits when it closes. Verified: parent SIGKILL → engine gone within 1 s. One engine per app launch on a random port; release builds launch only bundled absolute paths (no PATH lookup).

1. Sidecar exits when the parent dies (parent-PID watchdog / stdin EOF), so no orphaned server stays listening.
2. Only one instance per session; the port is not reused by a stale process.
3. Verify the sidecar binary path is the bundled one (no PATH lookup).
- **Accept:** kill the app with `kill -9` → no `statsem` backend process remains after 2 s.

### P0-8 · Secrets and privacy — ✅ done 15 Dec (owner actions remain)

> Verified: gitleaks clean on all commits since `8a633eb` and on every source folder (34 hits only in untracked `target/` build output). No telemetry or background network calls; external URLs only open on user clicks. Logging is enabled only in debug builds and never includes the session token or data. **Owner actions:** revoke the GitHub PAT from the earlier chat; treat the `CSPLS-…` key in commit `c0ce863` as exposed if it was ever valid.

1. Revoke the GitHub PAT pasted earlier (owner action). Scan git history and the working tree for secrets (`gitleaks detect`).
2. Make sure logs do not contain dataset contents, file contents or tokens; set log rotation and size cap.
3. Confirm no telemetry/network calls other than user-clicked links (grep for outbound URLs in frontend and Rust).
- **Accept:** gitleaks clean (or findings rotated); outbound-network grep reviewed.

### P0-9 · Dependency and supply-chain audit (T5) — ✅ done 15 Dec

> `deny.toml` added; `cargo deny check` passes (advisories, bans, licenses, sources) for both crates after updating yanked serde/pin-project-lite; chrono's unmaintained notice is a documented exception. `npm audit` high issues fixed earlier except exceljs→unzipper (zip-slip needs disk extraction; not used). 280 npm production packages reviewed: all permissive or build-only. Inventory in `docs/THIRD_PARTY_LICENSES.md`.

1. `cargo audit` and `cargo deny` (advisories, licenses, duplicate/banned crates) for `backend-rust` and `src-tauri`.
2. `npm audit --omit=dev` for frontend; upgrade or justify each high/critical.
3. Lockfiles committed and builds use `--locked`/`npm ci`.
4. License inventory of dependencies and bundled assets (fonts, icons) for commercial distribution.
- **Accept:** zero unresolved high/critical advisories; license report saved in `docs/`.

### P0-10 · Release build hardening (Windows first) — ✅ done 15 Dec (signing deferred by owner)

> Implemented: SQLite bundled (no Windows system library or vcpkg step); NSIS installs per user (no admin), WebView2 bootstrapper silent; CI keeps the Windows NSIS and Linux .deb installers as downloadable artifacts for manual testing and runs cargo-deny; bundle ships only the frontend build and the engine sidecar (`externalBin`), never `gpower/`, `report/` or samples. Engine tests run on Windows in CI. **Remaining (needs a Windows machine):** install/uninstall on clean Windows 10 and 11, SmartScreen behaviour without signing, OneDrive folders.

1. **Windows (primary beta target):** build the MSI/NSIS installer on Windows; per-user install; WebView2 bootstrapper strategy chosen; sidecar spawned without a console window; Windows path handling tested (drive letters, `\\?\` and UNC paths, reserved names `CON/NUL/...`, case-insensitive comparisons, OneDrive-synced folders); Windows Defender/SmartScreen behaviour checked. Authenticode code signing **deferred** (owner decision) — beta testers will see a SmartScreen warning; document this.
2. macOS: Developer ID signing + notarization **deferred** (owner decision, no Apple account yet).
2. Release profile: `panic` behavior reviewed, debug symbols stripped, `overflow-checks` considered for numeric code.
3. Ensure `gpower/`, sample studies, `report/` and test fixtures are not bundled (inspect the built `.app`).
4. Update mechanism (if any) uses signed updates only.
- **Accept:** clean install/uninstall on a fresh Windows 10 and 11 VM; bundle content listing reviewed; no stray backend process after uninstall.

### P0-11 · Regression tests and docs — ✅ done 15 Dec

> Security regression tests live beside the code they protect (`server.rs` token/host/origin/body/path tests, `study_io.rs` hostile-archive tests, `dataset_import.rs` damaged-file and fuzz-regression tests). `SECURITY.md` documents the model and the reporting contact.

1. Add a `security` test module in `backend-rust` covering P0-1 to P0-6.
2. Document the security model in `docs/SECURITY.md` (local-only, token, path policy, file limits) and add a "report a vulnerability" contact for the beta.

## Order of execution and estimate

| Step | Items | Est. effort |
| --- | --- | --- |
| 1 | P0-8 (owner PAT revoke), P0-9 audits — ✅ audits done 15 Dec (serde_json, react-router, dompurify, minimatch patched; exceljs/unzipper accepted: zip-slip needs disk extraction, not used) | 0.5 day |
| 2 | P0-1 token + P0-2 request validation | 1 day |
| 3 | P0-3 path policy | 1 day |
| 4 | P0-5 CSP/capabilities/XSS | 0.5–1 day |
| 5 | P0-4 parser limits + fuzzing (fuzzers run in background) | 1 day |
| 6 | P0-6, P0-7 resource and lifecycle | 0.5 day |
| 7 | P0-10 release build, P0-11 docs/tests | 0.5 day (+ Apple account access) |

Total ≈ 5–6 working days.

## Owner decisions (15 Dec 2026)

1. Code signing (Apple and Windows Authenticode) deferred; Windows is the primary beta platform.
2. Browser dev workflow not required; desktop app via `npx tauri dev` only.
3. Approved to install `cargo-audit`, `cargo-deny`, `cargo-fuzz`, `gitleaks` locally.
4. Vulnerability-report contact for `SECURITY.md`: rithvikv05@gmail.com.
