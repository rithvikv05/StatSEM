//! Study and workspace import/export.
//!
//! Archives are ordinary `.zip` files holding a `statsem-archive.json` manifest,
//! the workspace's `workspace.json` (workspace archives only) and consistent
//! snapshots of every `.stsm` study. A study file holds everything about a study:
//! its details, model names and families, specs, diagram layouts and styling,
//! datasets, results, snapshots, hypotheses and MGA reports.
//!
//! Every imported file is untrusted: archive entries are size-limited and only
//! known names are extracted, and every study is validated before it is copied.
use crate::project_store::{import_study_copy, validate_study_file, Dataset, Store};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

pub const MANIFEST: &str = "statsem-archive.json";
const FORMAT_VERSION: u64 = 1;
const MAX_ENTRIES: usize = 10_000;
const MAX_ENTRY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_RATIO: u64 = 500;
const MAX_SMARTPLS_DATASET_BYTES: u64 = 512 * 1024 * 1024;

/// Splits a workspace-relative study location into its parts. Accepts only
/// `<name>.stsm` or `Archive/<name>.stsm`, so nothing can point outside the folder.
pub fn study_entry_parts(entry: &str) -> Result<Vec<String>, String> {
    let invalid = || format!("Invalid study location: {entry}");
    if entry.is_empty() || entry.contains(':') || entry.contains('\0') || entry.contains('\\') {
        return Err(invalid());
    }
    let names: Vec<String> = Path::new(entry)
        .components()
        .map(|c| match c {
            Component::Normal(part) => part.to_str().map(str::to_owned).ok_or_else(invalid),
            _ => Err(invalid()),
        })
        .collect::<Result<_, _>>()?;
    let file = match names.as_slice() {
        [file] => file,
        [folder, file] if folder == "Archive" => file,
        _ => return Err(invalid()),
    };
    let stem = file.to_ascii_lowercase();
    if stem.strip_suffix(".stsm").is_none_or(|s| s.is_empty()) || file.starts_with('.') {
        return Err(invalid());
    }
    Ok(names)
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn temp_dir() -> Result<TempDir, String> {
    let path = std::env::temp_dir().join(format!("statsem-io-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(TempDir(path))
}

/// Removes its folder when dropped, so failed imports leave nothing behind.
struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn study_name(store: &Store, fallback: &str) -> String {
    store
        .metadata()
        .ok()
        .and_then(|m| m["name"].as_str().map(str::to_owned))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

fn zip_out_path(raw: &Path) -> PathBuf {
    if raw.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        raw.to_path_buf()
    } else {
        raw.with_extension("zip")
    }
}

/// Writes `files` (archive name, source path) plus a manifest to `out` atomically.
fn write_archive(out: &Path, manifest: &Value, files: &[(String, PathBuf)]) -> Result<(), String> {
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).ok_or("Choose where to save the archive")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let partial = parent.join(format!(".statsem-export-{}.zip.part", uuid::Uuid::new_v4()));
    let result = (|| {
        let file = fs::File::create(&partial).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        zip.start_file(MANIFEST, options).map_err(|e| e.to_string())?;
        zip.write_all(&serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        for (name, path) in files {
            zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
            let mut source = fs::File::open(path).map_err(|e| e.to_string())?;
            std::io::copy(&mut source, &mut zip).map_err(|e| e.to_string())?;
        }
        let mut writer = zip.finish().map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        drop(writer);
        fs::rename(&partial, out).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

fn manifest(kind: &str, name: &str) -> Value {
    json!({
        "format": format!("statsem-{kind}"),
        "format_version": FORMAT_VERSION,
        "app_version": env!("CARGO_PKG_VERSION"),
        "name": name,
        "exported_at": now(),
    })
}

/// Exports one study as `<name>.stsm` inside a zip archive.
pub fn export_study_zip(project: &Path, out: &Path) -> Result<Value, String> {
    let store = Store::new(project);
    store.metadata()?; // fails clearly if the study is missing or unreadable
    let out = zip_out_path(out);
    let file_name = project
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| study_entry_parts(n).is_ok())
        .map(str::to_owned)
        .unwrap_or_else(|| "Study.stsm".into());
    let temp = temp_dir()?;
    let snapshot = temp.0.join(&file_name);
    store.snapshot_to(&snapshot)?;
    let name = study_name(&store, file_name.trim_end_matches(".stsm"));
    write_archive(&out, &manifest("study", &name), &[(file_name, snapshot)])?;
    Ok(json!({"status":"success","zip_path":out}))
}

/// Exports a workspace: its `workspace.json` and every active and archived study.
pub fn export_workspace_zip(folder: &Path, out: &Path) -> Result<Value, String> {
    let mut ws = crate::server::read_workspace(folder)?;
    let out = zip_out_path(out);
    if out.starts_with(folder) {
        return Err("Save the workspace archive outside the workspace folder".into());
    }
    let temp = temp_dir()?;
    let mut files = Vec::new();
    let mut missing = Vec::new();
    for key in ["projects", "archived_projects"] {
        let Some(list) = ws.get_mut(key).and_then(Value::as_array_mut) else { continue };
        list.retain(|item| {
            let Some(entry) = item["path"].as_str() else { return false };
            let source = folder.join(entry);
            let target = temp.0.join(entry);
            let copied = target.parent().is_some_and(|p| fs::create_dir_all(p).is_ok())
                && Store::new(&source).snapshot_to(&target).is_ok();
            if copied {
                files.push((entry.replace('\\', "/"), target));
            } else {
                missing.push(item["name"].as_str().unwrap_or(entry).to_owned());
            }
            copied
        });
    }
    if let Some(object) = ws.as_object_mut() {
        object.remove("original_path");
        object.remove("archived_at");
    }
    let workspace_json = temp.0.join("workspace.json");
    fs::write(&workspace_json, serde_json::to_vec_pretty(&ws).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    files.push(("workspace.json".into(), workspace_json));
    let name = ws["name"].as_str().unwrap_or("Workspace").to_owned();
    write_archive(&out, &manifest("workspace", &name), &files)?;
    Ok(json!({"status":"success","zip_path":out,"skipped_studies":missing}))
}

/// Archive contents after safe extraction into a temporary folder.
struct Extracted {
    dir: TempDir,
    manifest: Option<Value>,
    workspace: Option<Value>,
    /// Workspace-relative study locations found in the archive.
    studies: Vec<String>,
}

/// Extracts only the manifest, `workspace.json` and valid study entries, with
/// limits on entry count, sizes and compression ratio (zip-bomb protection).
fn extract_archive(zip_path: &Path) -> Result<Extracted, String> {
    let file = fs::File::open(zip_path).map_err(|_| "Archive not found".to_string())?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|_| "This file is not a valid zip archive".to_string())?;
    if archive.len() > MAX_ENTRIES {
        return Err("The archive contains too many files".into());
    }
    let dir = temp_dir()?;
    let (mut manifest, mut workspace, mut studies, mut total) = (None, None, Vec::new(), 0u64);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let Ok(name) = entry.name().map(|n| n.into_owned()) else { continue };
        let wanted = name == MANIFEST || name == "workspace.json" || study_entry_parts(&name).is_ok();
        if !wanted {
            continue; // e.g. __MACOSX/ or .DS_Store: never written to disk
        }
        let declared = entry.size();
        if declared > MAX_ENTRY_BYTES
            || (declared > 1024 * 1024 && declared / entry.compressed_size().max(1) > MAX_RATIO)
        {
            return Err("The archive contains an entry that is too large".into());
        }
        let limit = if name.ends_with(".json") { 64 * 1024 * 1024 } else { MAX_ENTRY_BYTES };
        let target = if name.ends_with(".json") {
            dir.0.join(&name)
        } else {
            dir.0.join(study_entry_parts(&name)?.join(std::path::MAIN_SEPARATOR_STR))
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
        let written = std::io::copy(&mut (&mut entry).take(limit + 1), &mut output).map_err(|e| e.to_string())?;
        total += written;
        if written > limit || total > MAX_TOTAL_BYTES {
            return Err("The archive is too large to import".into());
        }
        drop(output);
        match name.as_str() {
            MANIFEST => manifest = serde_json::from_slice::<Value>(&fs::read(&target).map_err(|e| e.to_string())?).ok(),
            "workspace.json" => {
                workspace = Some(
                    serde_json::from_slice(&fs::read(&target).map_err(|e| e.to_string())?)
                        .map_err(|_| "The archive's workspace.json is invalid".to_string())?,
                )
            }
            _ => studies.push(name),
        }
    }
    if let Some(m) = &manifest {
        if m["format_version"].as_u64().is_some_and(|v| v > FORMAT_VERSION) {
            return Err("This archive was created by a newer version of StatSEM. Update StatSEM to import it.".into());
        }
    }
    Ok(Extracted { dir, manifest, workspace, studies })
}

fn archive_kind(extracted: &Extracted) -> &'static str {
    match extracted.manifest.as_ref().and_then(|m| m["format"].as_str()) {
        Some("statsem-workspace") => "workspace",
        Some("statsem-study") => "study",
        _ if extracted.workspace.is_some() => "workspace",
        _ => "study",
    }
}

/// The study and model entries the app adds to its sidebar for an imported study.
fn study_payload(store: &Store, workspace_id: &str, archived: bool) -> Result<(Value, Vec<Value>), String> {
    let path = crate::project_store::canonicalize_or_normalize(store.path());
    let id = path.to_string_lossy().into_owned();
    let catalog = store.catalog()?;
    let info = &catalog["study"];
    let fallback = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Study");
    let study = json!({
        "id": id, "workspaceId": workspace_id, "path": id,
        "name": info["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(fallback),
        "type": info["study_type"].as_str().unwrap_or("PLS-SEM"),
        "description": info["description"].as_str().unwrap_or(""),
        "createdAt": info["created_at"], "lastModified": "Just now", "isArchived": archived,
    });
    let models = catalog["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| json!({"id":m["id"],"studyId":id,"name":m["name"],"type":m["type"],"datasetId":m["dataset_id"],"lastModified":"Just now"}))
        .collect();
    Ok((study, models))
}

fn unique_study_path(workspace: &Path, name: &str) -> PathBuf {
    let base = crate::server::safe_study_name(name);
    let mut path = workspace.join(format!("{base}.stsm"));
    let mut n = 2;
    while path.exists() {
        path = workspace.join(format!("{base} ({n}).stsm"));
        n += 1;
    }
    path
}

/// Copies a study into a workspace under a unique name and registers it.
fn add_study_to_workspace(source: &Path, workspace: &Path, preferred_name: Option<&str>) -> Result<Value, String> {
    let mut ws = crate::server::read_workspace(workspace)?;
    validate_study_file(source)?;
    let name = preferred_name
        .map(str::to_owned)
        .or_else(|| {
            crate::sqlite::Connection::open_read_only(source)
                .ok()?
                .query("SELECT value FROM metadata WHERE key='name'", &[])
                .ok()?
                .first()?
                .first()?
                .as_str()
                .map(str::to_owned)
        })
        .filter(|n| !n.trim().is_empty())
        .or_else(|| source.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
        .unwrap_or_else(|| "Imported study".into());
    let destination = unique_study_path(workspace, &name);
    let store = import_study_copy(source, &destination)?;
    let filename = destination.file_name().and_then(|n| n.to_str()).ok_or("Invalid study name")?.to_owned();
    ws["projects"]
        .as_array_mut()
        .ok_or("Invalid workspace")?
        .push(json!({"path":filename,"name":study_name(&store, &name)}));
    ws["modified_at"] = json!(now());
    if let Err(error) = crate::server::write_workspace(workspace, &ws) {
        let _ = fs::remove_file(&destination);
        return Err(error);
    }
    let workspace_id = crate::project_store::canonicalize_or_normalize(workspace).to_string_lossy().into_owned();
    let (study, models) = study_payload(&store, &workspace_id, false)?;
    Ok(json!({"status":"success","project_path":study["path"],"studies":[study],"models":models}))
}

/// Imports a `.stsm` study file into a workspace.
pub fn import_study_file(file: &Path, workspace: &Path) -> Result<Value, String> {
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("stsm")) {
        return Err("Choose a StatSEM study file (.stsm) or study archive (.zip)".into());
    }
    add_study_to_workspace(file, workspace, None)
}

/// Imports a study archive (`.zip` holding one study) into a workspace.
pub fn import_study_zip(zip_path: &Path, workspace: &Path) -> Result<Value, String> {
    let extracted = extract_archive(zip_path)?;
    if archive_kind(&extracted) == "workspace" {
        return Err("This archive contains a whole workspace. Use Import Workspace instead.".into());
    }
    let root: Vec<_> = extracted.studies.iter().filter(|s| !s.starts_with("Archive/")).collect();
    let [entry] = root.as_slice() else {
        return Err("The archive must contain exactly one study".into());
    };
    let name = extracted.manifest.as_ref().and_then(|m| m["name"].as_str()).map(str::to_owned);
    add_study_to_workspace(&extracted.dir.0.join(entry.as_str()), workspace, name.as_deref())
}

/// Imports a workspace archive as a new workspace folder under `parent`.
pub fn import_workspace_zip(zip_path: &Path, parent: &Path) -> Result<Value, String> {
    let extracted = extract_archive(zip_path)?;
    if archive_kind(&extracted) != "workspace" {
        return Err("This archive contains a single study. Use Import Study instead.".into());
    }
    let mut ws = extracted.workspace.clone().ok_or("The archive has no workspace.json")?;
    if !ws.is_object() {
        return Err("The archive's workspace.json is invalid".into());
    }
    let name = ws["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or("Imported workspace").to_owned();
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let base = crate::server::safe_study_name(&name);
    let mut destination = parent.join(&base);
    let mut n = 2;
    while destination.exists() {
        destination = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    fs::create_dir_all(destination.join("Archive")).map_err(|e| e.to_string())?;
    let result = (|| {
        let mut imported = Vec::new();
        for key in ["projects", "archived_projects"] {
            let list = ws.get_mut(key).and_then(Value::as_array_mut).map(std::mem::take).unwrap_or_default();
            let mut kept = Vec::new();
            for item in list {
                let Some(entry) = item["path"].as_str().filter(|e| study_entry_parts(e).is_ok()) else { continue };
                if !extracted.studies.iter().any(|s| s == entry) {
                    continue;
                }
                let source = extracted.dir.0.join(study_entry_parts(entry)?.join(std::path::MAIN_SEPARATOR_STR));
                let target = destination.join(study_entry_parts(entry)?.join(std::path::MAIN_SEPARATOR_STR));
                if target.exists() {
                    continue; // duplicate entry in a hand-edited workspace.json
                }
                let store = import_study_copy(&source, &target)?;
                imported.push((store, key == "archived_projects"));
                kept.push(item);
            }
            ws[key] = Value::Array(kept);
        }
        if let Some(object) = ws.as_object_mut() {
            object.remove("original_path");
            object.remove("archived_at");
        }
        ws["modified_at"] = json!(now());
        crate::server::write_workspace(&destination, &ws)?;
        let path = crate::project_store::canonicalize_or_normalize(&destination);
        let workspace_id = path.to_string_lossy().into_owned();
        let (mut studies, mut models) = (Vec::new(), Vec::new());
        for (store, archived) in &imported {
            let (study, study_models) = study_payload(store, &workspace_id, *archived)?;
            studies.push(study);
            models.extend(study_models);
        }
        Ok(json!({"status":"success","path":path,
            "workspace":{"id":workspace_id,"name":name,"path":workspace_id,"projects":ws["projects"]},
            "studies":studies,"models":models}))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&destination);
    }
    result
}

// ---------------------------------------------------------------------------
// Detection
// ---------------------------------------------------------------------------

/// Classifies a selected file or folder so the app can pick the right import.
pub fn detect(path: &Path) -> Value {
    let name_of = |p: &Path| p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_owned();
    let Ok(meta) = fs::metadata(path) else {
        return json!({"kind":"not_found","valid":false,"error":"The selected item was not found"});
    };
    if meta.is_file() {
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        return match extension.as_str() {
            "stsm" => match validate_study_file(path) {
                Ok(()) => json!({"kind":"cspls_project","valid":true,"path":path,"project_name":name_of(path)}),
                Err(error) => json!({"kind":"error","valid":false,"error":error}),
            },
            "zip" => match extract_archive_listing(path) {
                Ok((kind, name, count)) if kind == "workspace" => json!({"kind":"cspls_workspace_zip","valid":true,"is_zip":true,"path":path,"name":name.unwrap_or_else(|| name_of(path)),"projects_count":count}),
                Ok((_, name, 1)) => json!({"kind":"cspls_project","valid":true,"is_zip":true,"path":path,"project_name":name.unwrap_or_else(|| name_of(path))}),
                Ok(_) => json!({"kind":"error","valid":false,"error":"This archive does not contain a StatSEM study or workspace"}),
                Err(error) => json!({"kind":"error","valid":false,"error":error}),
            },
            _ => json!({"kind":"file","valid":false,"error":"Choose a StatSEM study (.stsm), an archive (.zip) or a folder"}),
        };
    }
    if path.join("workspace.json").is_file() {
        let name = crate::server::read_workspace(path)
            .ok()
            .and_then(|ws| ws["name"].as_str().map(str::to_owned))
            .unwrap_or_else(|| name_of(path));
        return json!({"kind":"cspls_workspace","valid":true,"path":path,"name":name});
    }
    if let Some(project) = smartpls_project_summary(path) {
        return json!({"kind":"smartpls_project","valid":true,"path":path,"project_name":project.0,"datasets_count":project.1.len(),"datasets":project.1});
    }
    let projects = smartpls_workspace_projects(path);
    if !projects.is_empty() {
        return json!({"kind":"smartpls_workspace","valid":true,"path":path,"name":name_of(path),"projects_count":projects.len()});
    }
    json!({"kind":"unknown","valid":false,"error":"No StatSEM or SmartPLS files were found in this folder"})
}

/// Reads only the central directory: archive kind, manifest name and study count.
fn extract_archive_listing(path: &Path) -> Result<(&'static str, Option<String>, usize), String> {
    let file = fs::File::open(path).map_err(|_| "Archive not found".to_string())?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|_| "This file is not a valid zip archive".to_string())?;
    if archive.len() > MAX_ENTRIES {
        return Err("The archive contains too many files".into());
    }
    let names: Vec<String> = archive.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    let studies = names.iter().filter(|n| study_entry_parts(n).is_ok() && !n.starts_with("Archive/")).count();
    let mut manifest = None;
    if names.iter().any(|n| n == MANIFEST) {
        let mut text = String::new();
        archive
            .by_name(MANIFEST)
            .map_err(|e| e.to_string())?
            .take(1024 * 1024)
            .read_to_string(&mut text)
            .map_err(|_| "The archive manifest is invalid".to_string())?;
        manifest = serde_json::from_str::<Value>(&text).ok();
    }
    let name = manifest.as_ref().and_then(|m| m["name"].as_str()).map(str::to_owned);
    let kind = match manifest.as_ref().and_then(|m| m["format"].as_str()) {
        Some("statsem-workspace") => "workspace",
        Some("statsem-study") => "study",
        _ if names.iter().any(|n| n == "workspace.json") => "workspace",
        _ => "study",
    };
    Ok((kind, name, studies))
}

// ---------------------------------------------------------------------------
// SmartPLS datasets (plain-text files only; model files are not read)
// ---------------------------------------------------------------------------

/// A SmartPLS project folder holds model files plus plain-text datasets
/// (`.txt`/`.csv`, optionally with a `.settings` JSON naming the separator).
fn smartpls_project_summary(folder: &Path) -> Option<(String, Vec<String>)> {
    let entries: Vec<PathBuf> = fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).collect();
    let is_project = entries.iter().any(|p| {
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("splsm") || e.eq_ignore_ascii_case("meta"))
    });
    if !is_project {
        return None;
    }
    let datasets = entries
        .iter()
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("csv")))
        .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
        .filter(|n| !n.starts_with('.'))
        .collect::<Vec<_>>();
    let name = folder.file_name()?.to_str()?.to_owned();
    Some((name, datasets))
}

fn smartpls_workspace_projects(folder: &Path) -> Vec<PathBuf> {
    let mut projects: Vec<PathBuf> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && smartpls_project_summary(p).is_some())
                .collect()
        })
        .unwrap_or_default();
    projects.sort();
    projects
}

fn smartpls_separator(data: &Path, sample: &str) -> u8 {
    let settings = data.with_file_name(format!("{}.settings", data.file_name().and_then(|n| n.to_str()).unwrap_or("")));
    if let Some(code) = fs::read(&settings)
        .ok()
        .filter(|b| b.len() < 1024 * 1024)
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["separator"].as_str().map(str::to_ascii_uppercase))
    {
        if code.contains("COMMA") { return b','; }
        if code.contains("TAB") { return b'\t'; }
        if code.contains("SEMICOLON") { return b';'; }
    }
    let header = sample.lines().next().unwrap_or("");
    [b';', b',', b'\t']
        .into_iter()
        .max_by_key(|sep| header.bytes().filter(|b| b == sep).count())
        .unwrap_or(b',')
}

/// RFC 4180 style parsing with quoted fields; returns rows of raw strings.
fn parse_delimited(text: &str, sep: u8) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut quoted = false;
    let sep = sep as char;
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => { chars.next(); field.push('"'); }
                '"' => quoted = false,
                _ => field.push(c),
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') { chars.next(); }
            row.push(std::mem::take(&mut field));
            if !(row.len() == 1 && row[0].is_empty()) { rows.push(std::mem::take(&mut row)); } else { row.clear(); }
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn smartpls_dataset(path: &Path) -> Result<Dataset, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_SMARTPLS_DATASET_BYTES {
        return Err(format!("{} is too large to import", path.display()));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
    let mut rows = parse_delimited(&text, smartpls_separator(path, &text));
    if rows.len() < 2 {
        return Err(format!("{} has no data rows", path.display()));
    }
    let header = rows.remove(0);
    let mut columns = Vec::with_capacity(header.len());
    for (index, raw) in header.iter().enumerate() {
        let base = if raw.trim().is_empty() { format!("Column {}", index + 1) } else { raw.trim().to_owned() };
        let mut name = base.clone();
        let mut n = 2;
        while columns.contains(&name) { name = format!("{base} ({n})"); n += 1; }
        columns.push(name);
    }
    let width = columns.len();
    let rows = rows
        .into_iter()
        .map(|row| {
            (0..width)
                .map(|i| {
                    let cell = row.get(i).map(|s| s.trim()).unwrap_or("");
                    if cell.is_empty() {
                        Value::Null
                    } else if let Some(number) = cell.parse::<f64>().ok().filter(|v| v.is_finite()) {
                        json!(number)
                    } else {
                        json!(cell)
                    }
                })
                .collect()
        })
        .collect();
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("SmartPLS data").to_owned();
    Ok(Dataset { id: Some(format!("dataset-{}", uuid::Uuid::new_v4())), name, columns, rows, kind: "imported".into(), ..Default::default() })
}

/// Creates one StatSEM study per SmartPLS project, holding its datasets.
/// Models are not imported; researchers rebuild them on the canvas.
fn import_smartpls_projects(projects: &[PathBuf], workspace: &Path) -> Result<Value, String> {
    let mut ws = crate::server::read_workspace(workspace)?;
    let workspace_id = crate::project_store::canonicalize_or_normalize(workspace).to_string_lossy().into_owned();
    let (mut studies, mut created) = (Vec::new(), Vec::new());
    let result = (|| {
        for project in projects {
            let (name, files) = smartpls_project_summary(project).ok_or("Not a SmartPLS project folder")?;
            let datasets = files.iter().map(|f| smartpls_dataset(&project.join(f))).collect::<Result<Vec<_>, _>>()?;
            let destination = unique_study_path(workspace, &name);
            let store = Store::new(&destination);
            store.create(&name)?;
            created.push(destination.clone());
            store.save_catalog(&json!({"description": format!("Imported from SmartPLS project \"{name}\" (datasets only).")}), &[])?;
            for dataset in datasets {
                store.save_dataset(dataset)?;
            }
            let filename = destination.file_name().and_then(|n| n.to_str()).ok_or("Invalid study name")?.to_owned();
            ws["projects"].as_array_mut().ok_or("Invalid workspace")?.push(json!({"path":filename,"name":name}));
            studies.push(study_payload(&store, &workspace_id, false)?.0);
        }
        ws["modified_at"] = json!(now());
        crate::server::write_workspace(workspace, &ws)
    })();
    if let Err(error) = result {
        for path in created { let _ = fs::remove_file(path); }
        return Err(error);
    }
    Ok(json!({"status":"success","studies":studies,"models":[],"imported_from":"smartpls",
        "workspace":{"id":workspace_id,"name":ws["name"],"path":workspace_id,"projects":ws["projects"]}}))
}

pub fn import_smartpls_project(folder: &Path, workspace: &Path) -> Result<Value, String> {
    if smartpls_project_summary(folder).is_some() {
        return import_smartpls_projects(&[folder.to_path_buf()], workspace);
    }
    let projects = smartpls_workspace_projects(folder);
    if projects.is_empty() {
        return Err("No SmartPLS project was found in this folder".into());
    }
    import_smartpls_projects(&projects, workspace)
}

/// Turns a SmartPLS workspace folder into a new StatSEM workspace beside the
/// user's other workspaces; the SmartPLS folder itself is never modified.
pub fn import_smartpls_workspace(folder: &Path, parent: &Path) -> Result<Value, String> {
    let projects = smartpls_workspace_projects(folder);
    if projects.is_empty() {
        return Err("No SmartPLS projects were found in this folder".into());
    }
    let name = folder.file_name().and_then(|n| n.to_str()).unwrap_or("SmartPLS workspace").to_owned();
    let base = crate::server::safe_study_name(&name);
    let mut destination = parent.join(&base);
    let mut n = 2;
    while destination.exists() {
        destination = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    crate::server::create_workspace(&destination, &name)?;
    let result = import_smartpls_projects(&projects, &destination);
    if result.is_err() {
        let _ = fs::remove_dir_all(&destination);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> TempDir {
        temp_dir().unwrap()
    }

    fn sample_study(folder: &Path, name: &str) -> PathBuf {
        let path = folder.join(format!("{name}.stsm"));
        let store = Store::new(&path);
        store.create(name).unwrap();
        store.save_dataset(Dataset { id: Some("d1".into()), name: "Survey".into(), columns: vec!["x1".into(), "x2".into()], rows: vec![vec![json!(1), json!(2)], vec![json!(3), Value::Null]], kind: "imported".into(), ..Default::default() }).unwrap();
        let spec = json!({"constructs":[{"id":"A","indicators":["x1"]},{"id":"B","indicators":["x2"]}],"indicators":[],"paths":[{"from":"A","to":"B"}],"dataset_id":"d1"});
        let layout = json!({"nodes":[{"id":"A","x":10,"y":20,"style":{"fill":"#123456"}}],"edges":[{"from":"A","to":"B","style":{"color":"#abcdef","opacity":0.5}}]});
        store.save_model(&spec, &layout, Some("model-1")).unwrap();
        store.save_catalog(&json!({"name":name,"description":"Course demo","study_type":"PLS-SEM"}),
            &[json!({"id":"model-1","name":"Main model","type":"CB-SEM","dataset_id":"d1"})]).unwrap();
        store.save_results(crate::project_store::Results { results: json!({"paths":{"A->B":0.42}}), analysis_type: "pls".into(), spec: spec.clone(), diagram_layout: layout, model_id: Some("model-1".into()), dataset_id: Some("d1".into()), ..Default::default() }).unwrap();
        path
    }

    /// Every table of the study, row for row.
    fn dump(path: &Path) -> Vec<(String, Vec<Vec<Value>>)> {
        let db = crate::sqlite::Connection::open_read_only(path).unwrap();
        let mut tables: Vec<String> = db.query("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name", &[]).unwrap()
            .into_iter().map(|r| r[0].as_str().unwrap().to_owned()).collect();
        tables.sort();
        tables.into_iter().map(|t| { let rows = db.query(&format!("SELECT * FROM \"{t}\" ORDER BY 1"), &[]).unwrap(); (t, rows) }).collect()
    }

    #[test]
    fn study_round_trip_preserves_every_table_and_catalog() {
        let dir = temp();
        let ws_a = dir.0.join("A");
        let ws_b = dir.0.join("B");
        crate::server::create_workspace(&ws_a, "A").unwrap();
        crate::server::create_workspace(&ws_b, "B").unwrap();
        let study = sample_study(&ws_a, "Demo");
        let zip = dir.0.join("out").join("Demo export");
        let exported = export_study_zip(&study, &zip).unwrap();
        let zip = PathBuf::from(exported["zip_path"].as_str().unwrap());
        assert_eq!(zip.extension().unwrap(), "zip");
        assert_eq!(detect(&zip)["kind"], "cspls_project");
        let imported = import_study_zip(&zip, &ws_b).unwrap();
        let new_path = PathBuf::from(imported["project_path"].as_str().unwrap());
        assert_eq!(dump(&study), dump(&new_path), "study content changed in round trip");
        assert_eq!(imported["studies"][0]["description"], "Course demo");
        assert_eq!(imported["models"][0]["name"], "Main model");
        assert_eq!(imported["models"][0]["type"], "CB-SEM");
        assert_eq!(imported["models"][0]["datasetId"], "d1");
        // Importing again never overwrites: a second copy gets a new name.
        let again = import_study_file(&new_path, &ws_b).unwrap();
        assert_ne!(again["project_path"], imported["project_path"]);
        assert_eq!(crate::server::read_workspace(&ws_b).unwrap()["projects"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn workspace_round_trip_keeps_active_and_archived_studies() {
        let dir = temp();
        let ws = dir.0.join("Lab");
        crate::server::create_workspace(&ws, "Lab").unwrap();
        let active = sample_study(&ws, "One");
        let archived = sample_study(&ws.join("Archive"), "Two");
        let mut meta = crate::server::read_workspace(&ws).unwrap();
        meta["projects"] = json!([{"path":"One.stsm","name":"One"}]);
        meta["archived_projects"] = json!([{"path":"Archive/Two.stsm","name":"Two","archived_at":"2026-01-01"}]);
        crate::server::write_workspace(&ws, &meta).unwrap();
        let zip = dir.0.join("lab.zip");
        export_workspace_zip(&ws, &zip).unwrap();
        assert_eq!(detect(&zip)["kind"], "cspls_workspace_zip");
        let parent = dir.0.join("Imported");
        let result = import_workspace_zip(&zip, &parent).unwrap();
        let root = PathBuf::from(result["path"].as_str().unwrap());
        assert_eq!(dump(&active), dump(&root.join("One.stsm")));
        assert_eq!(dump(&archived), dump(&root.join("Archive").join("Two.stsm")));
        assert_eq!(result["studies"].as_array().unwrap().len(), 2);
        assert_eq!(result["studies"][1]["isArchived"], true);
        assert_eq!(result["models"].as_array().unwrap().len(), 2);
        // A second import lands in a new folder instead of merging.
        let second = import_workspace_zip(&zip, &parent).unwrap();
        assert_ne!(second["path"], result["path"]);
        // Export refuses to write inside the workspace being exported.
        assert!(export_workspace_zip(&ws, &ws.join("self.zip")).is_err());
    }

    #[test]
    fn hostile_archives_are_rejected_or_ignored() {
        let dir = temp();
        let ws = dir.0.join("W");
        crate::server::create_workspace(&ws, "W").unwrap();
        let write_zip = |name: &str, entries: &[(&str, &[u8])]| {
            let path = dir.0.join(name);
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            for (entry, data) in entries { zip.start_file(*entry, options).unwrap(); zip.write_all(data).unwrap(); }
            zip.finish().unwrap();
            path
        };
        // Path traversal names are never written anywhere.
        let evil = write_zip("evil.zip", &[("../../escape.stsm", b"x"), ("/abs.stsm", b"x"), ("Archive/../../e.stsm", b"x")]);
        assert!(import_study_zip(&evil, &ws).is_err());
        assert!(!dir.0.parent().unwrap().join("escape.stsm").exists());
        // A file pretending to be a study is refused.
        let fake = write_zip("fake.zip", &[("Fake.stsm", b"not a database at all, just text padding....")]);
        assert!(import_study_zip(&fake, &ws).unwrap_err().contains("not a StatSEM study"));
        // A newer archive format asks the user to update.
        let newer = write_zip("newer.zip", &[(MANIFEST, br#"{"format":"statsem-study","format_version":99}"#)]);
        assert!(import_study_zip(&newer, &ws).unwrap_err().contains("newer version"));
        // Zip bomb: highly compressible entry over the ratio limit.
        let bomb_path = dir.0.join("bomb.zip");
        {
            let mut zip = zip::ZipWriter::new(fs::File::create(&bomb_path).unwrap());
            zip.start_file("Bomb.stsm", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            zip.write_all(&vec![0u8; 8 * 1024 * 1024]).unwrap();
            zip.finish().unwrap();
        }
        assert!(import_study_zip(&bomb_path, &ws).unwrap_err().contains("too large"));
        // A study with a trigger is refused.
        let trap = dir.0.join("Trap.stsm");
        Store::new(&trap).create("Trap").unwrap();
        crate::sqlite::Connection::open(&trap, false).unwrap()
            .execute("CREATE TRIGGER t AFTER INSERT ON metadata BEGIN DELETE FROM datasets; END", &[]).unwrap();
        assert!(import_study_file(&trap, &ws).unwrap_err().contains("unexpected content"));
        assert!(crate::server::read_workspace(&ws).unwrap()["projects"].as_array().unwrap().is_empty());
    }

    #[test]
    fn study_entry_names_are_strict() {
        for good in ["Study.stsm", "Archive/Study.stsm", "a b-c_1.STSM"] {
            assert!(study_entry_parts(good).is_ok(), "{good}");
        }
        for bad in ["../x.stsm", "/etc/passwd", "Archive/../../x.stsm", "sub/x.stsm", "x.txt", ".stsm",
            "C:x.stsm", "x.stsm:stream", "", "Archive/a/b.stsm", "./x.stsm", "x.pls", "..\\x.stsm", ".hidden.stsm"] {
            assert!(study_entry_parts(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn smartpls_datasets_import_without_reading_model_files() {
        let dir = temp();
        let sp = dir.0.join("SmartPLS").join("Retail survey");
        fs::create_dir_all(&sp).unwrap();
        fs::write(sp.join("Model.splsm"), b"opaque").unwrap();
        fs::write(sp.join("data.txt"), "id;\"q 1\";q2\n1;4;\"a;b\"\n2;;5\n").unwrap();
        fs::write(sp.join("data.txt.settings"), r#"{"separator":"SEMICOLON"}"#).unwrap();
        fs::write(sp.join("other.csv"), "a,b\n1,2\n").unwrap();
        assert_eq!(detect(&sp)["kind"], "smartpls_project");
        assert_eq!(detect(sp.parent().unwrap())["kind"], "smartpls_workspace");
        let parent = dir.0.join("Workspaces");
        let result = import_smartpls_workspace(sp.parent().unwrap(), &parent).unwrap();
        let study = Store::new(result["studies"][0]["path"].as_str().unwrap());
        let datasets = study.datasets().unwrap();
        assert_eq!(datasets.as_array().unwrap().len(), 2);
        let data = study.dataset(Some(datasets.as_array().unwrap().iter().find(|d| d["name"] == "data").unwrap()["id"].as_str().unwrap())).unwrap();
        assert_eq!(data["columns"], json!(["id", "q 1", "q2"]));
        assert_eq!(data["rows"], json!([[1.0, 4.0, "a;b"], [2.0, null, 5.0]]));
        assert_eq!(fs::read(sp.join("Model.splsm")).unwrap(), b"opaque");
    }

    #[test]
    fn delimited_parser_handles_quotes_and_line_endings() {
        assert_eq!(parse_delimited("a,b\r\n\"x,\"\"y\"\"\",2\n\n", b','), vec![vec!["a", "b"], vec!["x,\"y\"", "2"]]);
        assert_eq!(parse_delimited("\u{feff}a\tb\n1\t2", b'\t'), vec![vec!["a", "b"], vec!["1", "2"]]);
    }
}
