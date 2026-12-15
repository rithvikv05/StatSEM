//! Native `.stsm` study storage: metadata, model catalog, specs, layouts,
//! datasets, results, snapshots, hypotheses and MGA reports in one SQLite file.
//! Legacy dataset conversion is a separate gate; unsupported legacy schemas
//! are rejected before modification rather than silently losing datasets.
use crate::{python_json, sqlite::Connection};
use chrono::{SecondsFormat, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

/// Return the current user's home directory across Unix/macOS and Windows.
pub fn user_home_dir() -> Result<PathBuf, String> {
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(profile));
    }
    if let (Some(drive), Some(path)) = (
        std::env::var_os("HOMEDRIVE").filter(|v| !v.is_empty()),
        std::env::var_os("HOMEPATH").filter(|v| !v.is_empty()),
    ) {
        let mut combined = PathBuf::from(drive);
        combined.push(path);
        return Ok(combined);
    }
    Err("Home directory is unavailable".into())
}

fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

/// Canonicalize an existing path, or canonicalize its deepest existing ancestor
/// and lexically normalize any not-yet-created trailing segments.
pub fn canonicalize_or_normalize(path: &Path) -> PathBuf {
    if path.exists() {
        if let Ok(canon) = fs::canonicalize(path) {
            return strip_windows_verbatim(canon);
        }
    }

    let mut existing_ancestor: Option<PathBuf> = None;
    let mut missing_parts: Vec<std::ffi::OsString> = Vec::new();
    let mut cursor = Some(path);
    while let Some(curr) = cursor {
        if curr.exists() {
            existing_ancestor = Some(curr.to_path_buf());
            break;
        }
        if let Some(name) = curr.file_name() {
            missing_parts.push(name.to_os_string());
        }
        cursor = curr.parent();
    }

    let mut base = match existing_ancestor {
        Some(ancestor) => fs::canonicalize(&ancestor)
            .map(strip_windows_verbatim)
            .unwrap_or(ancestor),
        None => std::env::current_dir().unwrap_or_default(),
    };

    for part in missing_parts.into_iter().rev() {
        let part_path = Path::new(&part);
        if matches!(part_path.components().next(), Some(Component::ParentDir)) {
            base.pop();
        } else if !matches!(part_path.components().next(), Some(Component::CurDir)) {
            base.push(part);
        }
    }
    base
}

fn extract_src_tauri_tilde_tail(raw: &str) -> Option<&str> {
    for marker in ["/src-tauri/~/", r"\src-tauri\~\", "src-tauri/~/", r"src-tauri\~\"] {
        if let Some(idx) = raw.find(marker) {
            let tail = &raw[idx + marker.len()..];
            return Some(tail.trim_start_matches(['/', '\\']));
        }
    }
    None
}

fn expand_tilde_only(raw: &str) -> Result<(PathBuf, Option<String>), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Path is required".into());
    }
    if trimmed == "~" {
        return Ok((user_home_dir()?, Some(String::new())));
    }
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        let clean_rest = rest.trim_start_matches(['/', '\\']);
        let home = user_home_dir()?;
        let expanded = if clean_rest.is_empty() {
            home
        } else {
            home.join(clean_rest)
        };
        return Ok((expanded, Some(clean_rest.to_string())));
    }
    if let Some(clean_rest) = extract_src_tauri_tilde_tail(trimmed) {
        let home = user_home_dir()?;
        let expanded = if clean_rest.is_empty() {
            home
        } else {
            home.join(clean_rest)
        };
        return Ok((expanded, Some(clean_rest.to_string())));
    }
    let path = PathBuf::from(trimmed);
    if path.is_relative() {
        let abs = std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(&path);
        return Ok((abs, None));
    }
    Ok((path, None))
}

fn copy_dir_without_journals(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.ends_with(".stsm-journal")
            || name_str.ends_with(".stsm-wal")
            || name_str.ends_with(".stsm-shm")
        {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if file_type.is_dir() {
            copy_dir_without_journals(&from, &to)?;
        } else if file_type.is_file() && !to.exists() {
            fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Non-destructively copy legacy `src-tauri/~/...` or `<cwd>/~/...` data to the
/// resolved `$HOME/...` location if the resolved target does not exist yet.
/// Existing `~/` sources are intentionally preserved so verification comes first.
pub fn migrate_legacy_tilde_if_needed(raw: &str, resolved: &Path) {
    if resolved.exists() {
        return;
    }
    let raw_trimmed = raw.trim();
    let mut legacy_candidates: Vec<PathBuf> = Vec::new();
    if let Some((_, Some(tail))) = expand_tilde_only(raw_trimmed).ok() {
        if !tail.is_empty() {
            if let Ok(cwd) = std::env::current_dir() {
                legacy_candidates.push(cwd.join("~").join(&tail));
                legacy_candidates.push(cwd.join("src-tauri").join("~").join(&tail));
            }
        }
    }
    let raw_path = PathBuf::from(raw_trimmed);
    if extract_src_tauri_tilde_tail(raw_trimmed).is_some() && raw_path.exists() {
        legacy_candidates.push(raw_path);
    }

    for legacy in legacy_candidates {
        if legacy == resolved || !legacy.exists() {
            continue;
        }
        if legacy.is_dir() {
            let _ = copy_dir_without_journals(&legacy, resolved);
            break;
        } else if legacy.is_file() {
            if let Some(parent) = resolved.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::copy(&legacy, resolved).is_ok() {
                break;
            }
        }
    }
}

/// Expand leading `~` (and legacy `src-tauri/~/`) to the OS home directory and
/// return a canonicalized path without modifying or deleting legacy directories.
pub fn resolve_user_path(raw: &str) -> Result<PathBuf, String> {
    let (expanded, _) = expand_tilde_only(raw)?;
    let resolved = canonicalize_or_normalize(&expanded);
    migrate_legacy_tilde_if_needed(raw, &resolved);
    Ok(canonicalize_or_normalize(&resolved))
}

pub struct Store {
    path: PathBuf,
    fixed_time: Option<String>,
}
impl Store {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let input = path.into();
        let resolved = input
            .to_str()
            .and_then(|s| resolve_user_path(s).ok())
            .unwrap_or_else(|| canonicalize_or_normalize(&input));
        Self {
            path: resolved,
            fixed_time: None,
        }
    }
    pub fn with_timestamp(path: impl Into<PathBuf>, timestamp: String) -> Self {
        let input = path.into();
        let resolved = input
            .to_str()
            .and_then(|s| resolve_user_path(s).ok())
            .unwrap_or_else(|| canonicalize_or_normalize(&input));
        Self {
            path: resolved,
            fixed_time: Some(timestamp),
        }
    }
    fn now(&self) -> String {
        self.fixed_time
            .clone()
            .unwrap_or_else(|| Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false))
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    fn ensure_resolved_path(&self) -> Result<(), String> {
        if self
            .path
            .components()
            .any(|c| matches!(c, Component::Normal(part) if part == "~"))
        {
            return Err(format!(
                "Unexpanded '~' directory component is not permitted in path: {}",
                self.path.display()
            ));
        }
        Ok(())
    }
    fn connect(&self) -> Result<Connection, String> {
        self.ensure_resolved_path()?;
        if !self.path.exists() {
            return Err(format!("Project not found: {}", self.path.display()));
        }
        let db = Connection::open(&self.path, false)?;
        schema(&db)?;
        Ok(db)
    }
    pub fn create(&self, name: &str) -> Result<Value, String> {
        self.ensure_resolved_path()?;
        if self.path.exists() {
            return Err("Project file already exists".into());
        }
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "Project file already exists".into()
                } else {
                    e.to_string()
                }
            })?;
        drop(file);
        let result = (|| {
            let db = Connection::open(&self.path, false)?;
            schema(&db)?;
            let tx = db.transaction()?;
            let now = self.now();
            for (key, value) in [
                ("name", name),
                ("created_at", now.as_str()),
                ("modified_at", now.as_str()),
                ("schema_version", "2.0"),
            ] {
                db.execute(
                    "INSERT OR REPLACE INTO metadata(key,value) VALUES (?,?)",
                    &[json!(key), json!(value)],
                )?;
            }
            db.execute("INSERT INTO model_spec(spec_json,diagram_layout_json,updated_at,model_key) VALUES (?,NULL,?,'default')",&[json!("{\"constructs\": [], \"indicators\": [], \"paths\": []}"),json!(now)])?;
            tx.commit()?;
            Ok(Value::Null)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&self.path);
        }
        result
    }
    pub fn metadata(&self) -> Result<Value, String> {
        let db = self.connect()?;
        Ok(Value::Object(
            db.query("SELECT key,value FROM metadata", &[])?
                .into_iter()
                .map(|row| (row[0].as_str().unwrap().to_owned(), row[1].clone()))
                .collect(),
        ))
    }
    /// Study details and the model list (names and families) stored in the file,
    /// so a study carries everything needed to reopen it on another machine.
    /// Models saved before the catalog existed are listed with `cataloged: false`.
    pub fn catalog(&self) -> Result<Value, String> {
        let db = self.connect()?;
        let meta: serde_json::Map<String, Value> = db
            .query("SELECT key,value FROM metadata WHERE key IN ('name','description','study_type','created_at')", &[])?
            .into_iter()
            .filter_map(|row| Some((row[0].as_str()?.to_owned(), row[1].clone())))
            .collect();
        let mut models: Vec<Value> = db
            .query("SELECT model_key,name,model_type,dataset_id,updated_at FROM model_catalog ORDER BY position,rowid", &[])?
            .into_iter()
            .map(|r| json!({"id":r[0],"name":r[1],"type":r[2],"dataset_id":r[3],"updated_at":r[4],"cataloged":true}))
            .collect();
        for r in db.query(
            "SELECT model_key,spec_json,updated_at FROM model_spec WHERE model_key IS NOT NULL AND model_key NOT IN (SELECT model_key FROM model_catalog) ORDER BY id",
            &[],
        )? {
            let spec: Value = r[1].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
            if spec["constructs"].as_array().is_none_or(Vec::is_empty) {
                continue; // empty placeholder rows such as the historical "default" model
            }
            models.push(json!({"id":r[0],"name":r[0],"type":"PLS-SEM","dataset_id":spec["dataset_id"],"updated_at":r[2],"cataloged":false}));
        }
        Ok(json!({"study":Value::Object(meta),"models":models}))
    }

    /// Replaces the stored study details and model list with the app's current state.
    pub fn save_catalog(&self, study: &Value, models: &[Value]) -> Result<Value, String> {
        fn bounded(value: &Value, max: usize) -> Option<String> {
            let text = value.as_str()?.trim();
            (!text.is_empty() && text.chars().count() <= max).then(|| text.to_owned())
        }
        let mut rows = Vec::with_capacity(models.len());
        for model in models {
            let id = bounded(&model["id"], 200).ok_or("Each model needs an id")?;
            let name = bounded(&model["name"], 300).ok_or("Each model needs a name")?;
            let kind = bounded(&model["type"], 64).ok_or("Each model needs a type")?;
            let dataset = bounded(&model["dataset_id"], 200);
            rows.push((id, name, kind, dataset));
        }
        let db = self.connect()?;
        let tx = db.transaction()?;
        let now = self.now();
        for (key, max) in [("name", 300), ("description", 20_000), ("study_type", 64)] {
            if let Some(value) = study.get(key) {
                if value.is_null() || value.as_str() == Some("") {
                    if key != "name" { db.execute("DELETE FROM metadata WHERE key=?", &[json!(key)])?; }
                } else {
                    let text = bounded(value, max).ok_or_else(|| format!("Invalid study {key}"))?;
                    db.execute("INSERT OR REPLACE INTO metadata(key,value) VALUES (?,?)", &[json!(key), json!(text)])?;
                }
            }
        }
        db.execute("DELETE FROM model_catalog", &[])?;
        for (position, (id, name, kind, dataset)) in rows.iter().enumerate() {
            db.execute(
                "INSERT OR REPLACE INTO model_catalog(model_key,name,model_type,dataset_id,position,updated_at) VALUES (?,?,?,?,?,?)",
                &[json!(id), json!(name), json!(kind), json!(dataset), json!(position as i64), json!(now)],
            )?;
        }
        tx.commit()?;
        Ok(json!({"status":"success","models":rows.len()}))
    }

    /// Writes a consistent, self-contained copy of the study (including changes
    /// still in the write-ahead log) to `destination`, which must not exist.
    pub fn snapshot_to(&self, destination: &Path) -> Result<(), String> {
        let db = self.connect()?;
        vacuum_into(&db, destination)
    }

    pub fn save_model(
        &self,
        spec: &Value,
        layout: &Value,
        key: Option<&str>,
    ) -> Result<Value, String> {
        let db = self.connect()?;
        let tx = db.transaction()?;
        let now = self.now();
        let key = key.filter(|s| !s.is_empty()).unwrap_or("default");
        let old = db.query("SELECT id FROM model_spec WHERE model_key=?", &[json!(key)])?;
        if let Some(row) = old.first() {
            db.execute(
                "UPDATE model_spec SET spec_json=?,diagram_layout_json=?,updated_at=? WHERE id=?",
                &[
                    encoded(spec),
                    optional_json(layout),
                    json!(now),
                    row[0].clone(),
                ],
            )?;
        } else {
            db.execute("INSERT INTO model_spec(spec_json,diagram_layout_json,updated_at,model_key) VALUES (?,?,?,?)",&[encoded(spec),optional_json(layout),json!(now),json!(key)])?;
        }
        modified(&db, &now)?;
        tx.commit()?;
        Ok(Value::Null)
    }
    pub fn load_model(&self, key: Option<&str>) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(Value::Null);
        }
        let db = self.connect()?;
        let key = key.filter(|s| !s.is_empty());
        let mut rows=db.query("SELECT spec_json,diagram_layout_json,updated_at,model_key FROM model_spec WHERE model_key=?",&[json!(key.unwrap_or("default"))])?;
        if rows.is_empty() && key.is_none() {
            rows=db.query("SELECT spec_json,diagram_layout_json,updated_at,model_key FROM model_spec ORDER BY id ASC LIMIT 1",&[])?;
        }
        let Some(row) = rows.first() else {
            return Ok(Value::Null);
        };
        Ok(
            json!({"spec":decoded(&row[0])?,"diagram_layout":decoded(&row[1])?,"updated_at":row[2],"model_key":row[3]}),
        )
    }
    pub fn hypotheses(&self, model: &str) -> Result<Value, String> {
        if !self.path.exists() { return Ok(json!({})); }
        let db = self.connect()?;
        let mut entries = serde_json::Map::new();
        for row in db.query("SELECT effect_key,hypothesis_json FROM model_hypotheses WHERE model_key=?", &[json!(model)])? {
            entries.insert(row[0].as_str().ok_or("Invalid hypothesis key")?.into(), decoded(&row[1])?);
        }
        Ok(Value::Object(entries))
    }
    pub fn save_hypothesis(&self, model: &str, effect: &str, value: &Value) -> Result<Value, String> {
        let valid = effect.len() <= 4096 && serde_json::from_str::<Vec<String>>(effect).ok().is_some_and(|path| {
            path.iter().all(|part| !part.is_empty()) && match path.first().map(String::as_str) {
                Some("path") => path.len() == 3,
                Some("indirect") => path.len() >= 4,
                _ => false,
            }
        });
        if !valid {
            return Err("Invalid hypothesis effect key".into());
        }
        let db = self.connect()?;
        let tx = db.transaction()?;
        if value.is_null() {
            db.execute("DELETE FROM model_hypotheses WHERE model_key=? AND effect_key=?", &[json!(model),json!(effect)])?;
        } else {
            let label = value["label"].as_str().map(str::trim).filter(|v| !v.is_empty() && v.chars().count() <= 24)
                .ok_or("Enter a hypothesis label of up to 24 characters")?;
            let statement = value["statement"].as_str().filter(|v| v.chars().count() <= 500)
                .ok_or("Hypothesis text must be no longer than 500 characters")?;
            let direction = value["direction"].as_str().filter(|v| matches!(*v, "+" | "-" | "+/-"))
                .ok_or("Choose an expected direction")?;
            let decision = value["decision"].as_str().filter(|v| matches!(*v, "" | "supported" | "not_supported" | "inconclusive"))
                .ok_or("Invalid hypothesis decision")?;
            let evidence = value["evidence"].as_str().filter(|v| v.len() <= 512).ok_or("Invalid hypothesis evidence reference")?;
            let duplicate = db.query("SELECT effect_key FROM model_hypotheses WHERE model_key=? AND label=? COLLATE NOCASE AND effect_key<>?",
                &[json!(model),json!(label),json!(effect)])?;
            if !duplicate.is_empty() { return Err(format!("Hypothesis label '{label}' is already in use")); }
            let data = json!({"label":label,"statement":statement.trim(),"direction":direction,"decision":decision,"evidence":evidence});
            db.execute("INSERT INTO model_hypotheses(model_key,effect_key,label,hypothesis_json) VALUES (?,?,?,?) ON CONFLICT(model_key,effect_key) DO UPDATE SET label=excluded.label,hypothesis_json=excluded.hypothesis_json",
                &[json!(model),json!(effect),json!(label),encoded(&data)])?;
        }
        modified(&db, &self.now())?;
        tx.commit()?;
        Ok(json!({"status":"success"}))
    }
    pub fn rename_model(&self, key: &str, name: &str) -> Result<Value, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Model name cannot be empty".into());
        }
        let db = self.connect()?;
        let tx = db.transaction()?;
        let rows = db.query(
            "SELECT spec_json FROM model_spec WHERE model_key=?",
            &[json!(key)],
        )?;
        let Some(row) = rows.first() else {
            return Err(format!("Model '{key}' not found"));
        };
        let mut spec = decoded(&row[0])?;
        if spec.is_null() {
            spec = json!({});
        }
        spec.as_object_mut()
            .ok_or("Model spec must be an object")?
            .insert("name".into(), json!(name));
        let now = self.now();
        db.execute(
            "UPDATE model_spec SET spec_json=?,updated_at=? WHERE model_key=?",
            &[encoded(&spec), json!(now), json!(key)],
        )?;
        modified(&db, &now)?;
        tx.commit()?;
        Ok(json!({"status":"renamed","model_id":key,"new_name":name}))
    }
    pub fn save_results(&self, o: Results) -> Result<Value, String> {
        let db = self.connect()?;
        let tx = db.transaction()?;
        let now = self.now();
        let key = o
            .model_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        // Preserve the previous result with all of its original metadata before
        // replacing the legacy active-result slot. Older projects continue to
        // read that slot unchanged.
        if o.analysis_type == "pls" {
            let previous = db.query(
                "SELECT id, results_json FROM results WHERE algorithm=? AND model_key=? AND (analysis_type='pls' OR analysis_type IS NULL) ORDER BY id DESC LIMIT 1",
                &[json!(o.algorithm), json!(key)],
            )?;
            if let Some(row) = previous.first() {
                let result = decoded(&row[1])?;
                let kind = if result["is_mga"] == true {
                    if result["mga_type"] == "permutation" { "_saved_permutation" } else { "_saved_mga" }
                } else if !result["bootstrap"].is_null() || result["is_bootstrap"] == true {
                    "_saved_bootstrap"
                } else {
                    "_saved_pls"
                };
                db.execute("DELETE FROM results WHERE algorithm=? AND model_key=? AND analysis_type=?", &[json!(o.algorithm), json!(key), json!(kind)])?;
                db.execute("UPDATE results SET analysis_type=? WHERE id=?", &[json!(kind), row[0].clone()])?;
            }
        }
        let delete_query = if o.analysis_type == "pls" {
            "DELETE FROM results WHERE algorithm=? AND model_key=? AND (analysis_type=? OR analysis_type IS NULL)"
        } else {
            "DELETE FROM results WHERE algorithm=? AND model_key=? AND analysis_type=?"
        };
        db.execute(delete_query, &[json!(o.algorithm), json!(key), json!(o.analysis_type)])?;
        db.execute("INSERT INTO results(algorithm,analysis_type,results_json,created_at,model_key,spec_json,diagram_layout_json,dataset_id,dataset_hash,spec_hash,params_json) VALUES (?,?,?,?,?,?,?,?,?,?,?)",
            &[json!(o.algorithm),json!(o.analysis_type),encoded(&o.results),json!(now),json!(key),optional_json(&o.spec),optional_json(&o.diagram_layout),json!(o.dataset_id),json!(o.dataset_hash),json!(python_json::spec_hash(&o.spec)),optional_json(&o.params)])?;
        modified(&db, &now)?;
        tx.commit()?;
        Ok(json!({"status":"saved","created_at":now}))
    }
    pub fn load_results(
        &self,
        algorithm: &str,
        key: Option<&str>,
        analysis: Option<&str>,
    ) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(Value::Null);
        }
        let key = key.filter(|s| !s.is_empty());
        let analysis = analysis.filter(|s| !s.is_empty());
        let db = self.connect()?;
        let select="SELECT algorithm,analysis_type,results_json,created_at,model_key,spec_json,diagram_layout_json,dataset_id,dataset_hash,spec_hash,params_json FROM results WHERE algorithm=?";
        let mut query = select.to_owned();
        let mut args = vec![json!(algorithm)];
        if let Some(key) = key {
            query.push_str(" AND model_key=?");
            args.push(json!(key));
        } else {
            query.push_str(" AND (model_key IS NULL OR model_key='' OR model_key='default')");
        }
        if let Some(analysis) = analysis {
            if analysis == "pls" {
                // Older project files can have a NULL type for the base model.
                query.push_str(" AND (analysis_type=? OR analysis_type IS NULL)");
            } else {
                query.push_str(" AND analysis_type=?");
            }
            args.push(json!(analysis));
        }
        query.push_str(" ORDER BY id DESC LIMIT 1");
        let mut rows = db.query(&query, &args)?;
        if rows.is_empty() && analysis.is_none() && key.is_none() {
            rows = db.query(
                &format!("{select} ORDER BY id DESC LIMIT 1"),
                &[json!(algorithm)],
            )?;
        }
        let Some(row) = rows.first() else {
            return Ok(Value::Null);
        };
        let current = self.load_model(key)?;
        let saved_hash = row[9].as_str().filter(|s| !s.is_empty());
        let stale = !current.is_null()
            && saved_hash.is_some_and(|s| s != python_json::spec_hash(&current["spec"]));
        Ok(
            json!({"algorithm":algorithm,"analysis_type":row[1],"results":decoded(&row[2])?,"created_at":row[3],"spec":decoded(&row[5])?,"diagram_layout":decoded(&row[6])?,"model_key":row[4],"dataset_id":row[7],"dataset_hash":row[8],"stale":stale,"params":decoded(&row[10])?}),
        )
    }
    pub fn list_analysis_types(&self, key: Option<&str>) -> Result<Vec<String>, String> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let db = self.connect()?;
        let key = key.filter(|s| !s.is_empty()).unwrap_or("default");
        let rows = db.query(
            "SELECT COALESCE(NULLIF(analysis_type,''),'pls') AS kind FROM results WHERE algorithm='pls' AND (model_key=? OR (?='default' AND (model_key IS NULL OR model_key=''))) GROUP BY kind ORDER BY MAX(id) DESC",
            &[json!(key), json!(key)],
        )?;
        Ok(rows.into_iter().filter_map(|row| row[0].as_str().map(str::to_owned)).collect())
    }

    pub fn list_dataset_statistics(&self, dataset_id: &str) -> Result<Value, String> {
        if !self.path.exists() { return Ok(json!([])); }
        let db = self.connect()?;
        let rows = db.query("SELECT analysis_type,results_json,created_at FROM results WHERE algorithm='dataset_statistics' AND dataset_id=? ORDER BY id DESC", &[json!(dataset_id)])?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(json!({"id":row[0],"data":decoded(&row[1])?,"created_at":row[2]}));
        }
        Ok(json!(items))
    }
    pub fn save_snapshot(&self, o: Snapshot) -> Result<Value, String> {
        let db = self.connect()?;
        let tx = db.transaction()?;
        let id = o.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let now = self.now();
        db.execute("INSERT INTO snapshots(id,name,description,algorithm,results_json,model_spec_json,diagram_layout_json,created_at,source_model_id) VALUES (?,?,?,?,?,?,?,?,?)",
            &[json!(id),json!(o.name),json!(o.description),json!(o.algorithm),encoded(&o.results),encoded(&o.spec),encoded(&o.diagram_layout),json!(now),json!(o.source_model_id)])?;
        modified(&db, &now)?;
        tx.commit()?;
        Ok(
            json!({"id":id,"name":o.name,"description":o.description,"algorithm":o.algorithm,"created_at":now,"source_model_id":o.source_model_id}),
        )
    }
    pub fn list_snapshots(&self) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(json!([]));
        }
        let db = self.connect()?;
        Ok(json!(db.query("SELECT id,name,description,algorithm,created_at,source_model_id FROM snapshots ORDER BY created_at DESC",&[])?.into_iter().map(|r|json!({"id":r[0],"name":r[1],"description":r[2],"algorithm":r[3],"created_at":r[4],"source_model_id":r[5]})).collect::<Vec<_>>()))
    }
    pub fn snapshot(&self, id: &str) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(Value::Null);
        }
        let db = self.connect()?;
        let rows=db.query("SELECT id,name,description,algorithm,results_json,model_spec_json,diagram_layout_json,created_at,source_model_id FROM snapshots WHERE id=?",&[json!(id)])?;
        let Some(row) = rows.first() else {
            return Ok(Value::Null);
        };
        Ok(
            json!({"id":row[0],"name":row[1],"description":row[2],"algorithm":row[3],"results":decoded(&row[4])?,"spec":decoded(&row[5])?,"diagram_layout":decoded(&row[6])?,"created_at":row[7],"source_model_id":row[8]}),
        )
    }
    pub fn delete_snapshot(&self, id: &str) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(json!(false));
        }
        let db = self.connect()?;
        let tx = db.transaction()?;
        db.execute("DELETE FROM snapshots WHERE id=?", &[json!(id)])?;
        modified(&db, &self.now())?;
        tx.commit()?;
        Ok(json!(true))
    }
    pub fn model_from_snapshot(
        &self,
        snapshot: &str,
        id: &str,
        name: &str,
    ) -> Result<Value, String> {
        let snapshot = self.snapshot(snapshot)?;
        if snapshot.is_null() {
            return Err("Snapshot not found".into());
        }
        let mut spec = snapshot.get("spec").cloned().unwrap_or(json!({}));
        spec.as_object_mut()
            .ok_or("Snapshot model spec must be an object")?
            .insert("name".into(), json!(name));
        let layout = snapshot.get("diagram_layout").cloned().unwrap_or(json!({}));
        self.save_model(&spec, &layout, Some(id))?;
        if let Some(entries) = snapshot["results"]["_statsemHypotheses"].as_object() {
            for (key, hypothesis) in entries {
                self.save_hypothesis(id, key, hypothesis)?;
            }
        }
        if truth(&snapshot["results"]) {
            self.save_results(Results {
                model_id: Some(id.into()),
                algorithm: snapshot["algorithm"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("pls")
                    .into(),
                results: snapshot["results"].clone(),
                spec: spec.clone(),
                diagram_layout: layout.clone(),
                ..Results::default()
            })?;
        }
        Ok(
            json!({"status":"created","model_id":id,"name":name,"results":snapshot["results"],"diagram_layout":layout,"spec":spec}),
        )
    }
    pub fn duplicate_model(&self, source: &str, target: &str) -> Result<Value, String> {
        let mut model = self.load_model(Some(source))?;
        if model.is_null() {
            model = self.load_model(None)?;
        }
        let spec = model.get("spec").cloned().unwrap_or(json!({}));
        let layout = model.get("diagram_layout").cloned().unwrap_or(json!({}));
        self.save_model(&spec, &layout, Some(target))?;
        let db = self.connect()?;
        db.execute("INSERT OR IGNORE INTO model_hypotheses(model_key,effect_key,label,hypothesis_json) SELECT ?,effect_key,label,hypothesis_json FROM model_hypotheses WHERE model_key=?",
            &[json!(target),json!(source)])?;
        let old = self.load_results("pls", Some(source), None)?;
        if old.get("results").is_some_and(truth) {
            self.save_results(Results {
                model_id: Some(target.into()),
                algorithm: "pls".into(),
                results: old["results"].clone(),
                spec: old
                    .get("spec")
                    .filter(|v| truth(v))
                    .unwrap_or(&spec)
                    .clone(),
                diagram_layout: old
                    .get("diagram_layout")
                    .filter(|v| truth(v))
                    .unwrap_or(&layout)
                    .clone(),
                ..Results::default()
            })?;
        }
        Ok(json!({"status":"duplicated","model_id":target}))
    }
    pub fn save_dataset(&self, dataset: Dataset) -> Result<Value, String> {
        if dataset.columns.is_empty()
            || dataset
                .rows
                .iter()
                .any(|row| row.len() != dataset.columns.len())
        {
            return Err("Dataset columns and rows are inconsistent".into());
        }
        let db = self.connect()?;
        let tx = db.transaction()?;
        let now = self.now();
        let id = dataset.id.unwrap_or_else(|| "1".into());
        let values = json!({"columns":dataset.columns,"rows":dataset.rows});
        let hash = dataset_hash(&values);
        db.execute(
            "INSERT OR REPLACE INTO dataset_values(dataset_id,values_json) VALUES (?,?)",
            &[json!(id), encoded(&values)],
        )?;
        let data_groups_param = if dataset.data_groups.is_null() {
            let existing = db.query("SELECT data_groups_json FROM datasets WHERE id=?", &[json!(id)])?;
            existing.first().and_then(|r| r.first()).cloned().unwrap_or(Value::Null)
        } else {
            optional_json(&dataset.data_groups)
        };
        db.execute("INSERT OR REPLACE INTO datasets(id,name,parent_id,kind,derivation_json,n_rows,n_cols,hash,settings_json,created_at,data_groups_json) VALUES (?,?,?,?,?,?,?,?,?,COALESCE((SELECT created_at FROM datasets WHERE id=?),?),?)",&[
            json!(id),json!(dataset.name),json!(dataset.parent_id),json!(dataset.kind),optional_json(&dataset.derivation),json!(values["rows"].as_array().unwrap().len()),json!(values["columns"].as_array().unwrap().len()),json!(hash),optional_json(&dataset.settings),json!(id),json!(now),data_groups_param])?;
        modified(&db, &now)?;
        tx.commit()?;
        Ok(
            json!({"status":"success","dataset_id":id,"dataset_name":dataset.name,"row_count":values["rows"].as_array().unwrap().len(),"n_rows":values["rows"].as_array().unwrap().len(),"column_count":values["columns"].as_array().unwrap().len(),"n_cols":values["columns"].as_array().unwrap().len(),"hash":hash}),
        )
    }
    pub fn rename_dataset(&self, id: &str, name: &str) -> Result<Value, String> {
        let name = name.trim();
        if name.is_empty() { return Err("Dataset name cannot be empty".into()); }
        let db = self.connect()?;
        let tx = db.transaction()?;
        if db.query("SELECT id FROM datasets WHERE id=?", &[json!(id)])?.is_empty() {
            return Err("Dataset not found".into());
        }
        db.execute("UPDATE datasets SET name=? WHERE id=?", &[json!(name), json!(id)])?;
        modified(&db, &self.now())?;
        tx.commit()?;
        Ok(json!({"status":"success","dataset_id":id,"dataset_name":name}))
    }
    pub fn update_dataset_groups(&self, id: Option<&str>, data_groups: &Value) -> Result<Value, String> {
        let db = self.connect()?;
        let tx = db.transaction()?;
        let id = id.filter(|s| !s.is_empty()).unwrap_or("1");
        let now = self.now();
        db.execute(
            "UPDATE datasets SET data_groups_json=? WHERE id=?",
            &[optional_json(data_groups), json!(id)],
        )?;
        modified(&db, &now)?;
        tx.commit()?;
        Ok(json!({"status":"success","dataset_id":id,"dataGroups":data_groups}))
    }
    pub fn dataset(&self, id: Option<&str>) -> Result<Value, String> {
        let db = self.connect()?;
        let id = id.unwrap_or("1");
        let rows=db.query("SELECT d.id,d.name,d.parent_id,d.kind,d.derivation_json,d.n_rows,d.n_cols,d.hash,d.settings_json,d.created_at,v.values_json,d.data_groups_json FROM datasets d JOIN dataset_values v ON d.id=v.dataset_id WHERE d.id=?",&[json!(id)])?;
        let Some(row) = rows.first() else {
            return Ok(Value::Null);
        };
        let values = decoded(&row[10])?;
        let raw_groups = decoded(&row[11])?;
        let data_groups = if raw_groups.is_array() { raw_groups } else { json!([]) };
        Ok(
            json!({"id":row[0],"name":row[1],"dataset_name":row[1],"parent_id":row[2],"kind":row[3],"derivation":decoded(&row[4])?,"n_rows":row[5],"n_cols":row[6],"hash":row[7],"settings":decoded(&row[8])?,"created_at":row[9],"columns":values["columns"],"rows":values["rows"],"data_groups":data_groups,"dataGroups":data_groups}),
        )
    }
    pub fn datasets(&self) -> Result<Value, String> {
        let db = self.connect()?;
        Ok(json!(db.query("SELECT id,name,parent_id,kind,n_rows,n_cols,hash,created_at FROM datasets ORDER BY created_at ASC",&[])?.into_iter().map(|r|json!({"id":r[0],"name":r[1],"parent_id":r[2],"kind":r[3],"n_rows":r[4],"n_cols":r[5],"hash":r[6],"created_at":r[7]})).collect::<Vec<_>>()))
    }
    pub fn delete_dataset(&self, id: &str) -> Result<bool, String> {
        let db = self.connect()?;
        let tx = db.transaction()?;
        db.execute(
            "DELETE FROM dataset_values WHERE dataset_id=?",
            &[json!(id)],
        )?;
        db.execute(
            "DELETE FROM dataset_columns WHERE dataset_id=?",
            &[json!(id)],
        )?;
        db.execute("DELETE FROM datasets WHERE id=?", &[json!(id)])?;
        modified(&db, &self.now())?;
        tx.commit()?;
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_mga_report(
        &self,
        id: &str,
        report_type: &str,
        title: &str,
        model_key: Option<&str>,
        dataset_id: Option<&str>,
        spec: &Value,
        result: &Value,
        created_at: &str,
    ) -> Result<Value, String> {
        let db = self.connect()?;
        let tx = db.transaction()?;
        let key = model_key.filter(|s| !s.is_empty()).unwrap_or("default");
        db.execute(
            "INSERT OR REPLACE INTO mga_reports(id,report_type,title,model_key,dataset_id,spec_json,result_json,created_at) VALUES (?,?,?,?,?,?,?,?)",
            &[
                json!(id),
                json!(report_type),
                json!(title),
                json!(key),
                json!(dataset_id),
                optional_json(spec),
                encoded(result),
                json!(created_at),
            ],
        )?;
        modified(&db, &self.now())?;
        tx.commit()?;
        Ok(json!({"status": "saved", "id": id, "createdAt": created_at}))
    }

    pub fn list_mga_reports(&self, model_key: Option<&str>) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(json!([]));
        }
        let db = self.connect()?;
        let rows = if let Some(key) = model_key.filter(|s| !s.is_empty()) {
            db.query(
                "SELECT id,report_type,title,model_key,dataset_id,created_at FROM mga_reports WHERE model_key=? ORDER BY created_at DESC",
                &[json!(key)],
            )?
        } else {
            db.query(
                "SELECT id,report_type,title,model_key,dataset_id,created_at FROM mga_reports ORDER BY created_at DESC",
                &[],
            )?
        };
        Ok(json!(rows
            .into_iter()
            .map(|r| json!({
                "id": r[0],
                "reportType": r[1],
                "title": r[2],
                "modelKey": r[3],
                "datasetId": r[4],
                "createdAt": r[5],
            }))
            .collect::<Vec<_>>()))
    }

    pub fn get_mga_report(&self, id: &str) -> Result<Value, String> {
        if !self.path.exists() {
            return Ok(Value::Null);
        }
        let db = self.connect()?;
        let rows = db.query(
            "SELECT result_json FROM mga_reports WHERE id=?",
            &[json!(id)],
        )?;
        let Some(row) = rows.first() else {
            return Ok(Value::Null);
        };
        decoded(&row[0])
    }

    pub fn delete_mga_report(&self, id: &str) -> Result<bool, String> {
        if !self.path.exists() {
            return Ok(false);
        }
        let db = self.connect()?;
        let tx = db.transaction()?;
        db.execute("DELETE FROM mga_reports WHERE id=?", &[json!(id)])?;
        modified(&db, &self.now())?;
        tx.commit()?;
        Ok(true)
    }
}
fn truth(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}
fn encoded(v: &Value) -> Value {
    json!(serde_json::to_string(v).unwrap())
}
fn optional_json(v: &Value) -> Value {
    if v.is_null() {
        Value::Null
    } else {
        encoded(v)
    }
}
fn decoded(v: &Value) -> Result<Value, String> {
    v.as_str()
        .filter(|s| !s.is_empty())
        .map(|s| serde_json::from_str(s).map_err(|e| e.to_string()))
        .unwrap_or(Ok(Value::Null))
}
fn modified(db: &Connection, now: &str) -> Result<(), String> {
    db.execute(
        "UPDATE metadata SET value=? WHERE key='modified_at'",
        &[json!(now)],
    )?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Results {
    pub algorithm: String,
    pub results: Value,
    pub model_id: Option<String>,
    pub spec: Value,
    pub diagram_layout: Value,
    pub analysis_type: String,
    pub dataset_id: Option<String>,
    pub dataset_hash: Option<String>,
    pub params: Value,
}
impl Default for Results {
    fn default() -> Self {
        Self {
            algorithm: "pls".into(),
            results: Value::Null,
            model_id: None,
            spec: Value::Null,
            diagram_layout: Value::Null,
            analysis_type: "pls".into(),
            dataset_id: None,
            dataset_hash: None,
            params: Value::Null,
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub algorithm: String,
    pub results: Value,
    pub spec: Value,
    pub diagram_layout: Value,
    pub source_model_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(default)]
pub struct Dataset {
    pub id: Option<String>,
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    pub parent_id: Option<String>,
    pub kind: String,
    pub derivation: Value,
    pub settings: Value,
    #[serde(alias = "dataGroups")]
    pub data_groups: Value,
}
impl Default for Dataset {
    fn default() -> Self {
        Self {
            id: None,
            name: "Imported data".into(),
            columns: vec![],
            rows: vec![],
            parent_id: None,
            kind: "imported".into(),
            derivation: Value::Null,
            settings: Value::Null,
            data_groups: Value::Null,
        }
    }
}
fn dataset_hash(values: &Value) -> String {
    let mut h = Sha256::new();
    h.update(serde_json::to_vec(values).unwrap());
    format!("{:x}", h.finalize())[..16].into()
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            id: None,
            name: String::new(),
            description: String::new(),
            algorithm: "pls".into(),
            results: Value::Null,
            spec: Value::Null,
            diagram_layout: Value::Null,
            source_model_id: None,
        }
    }
}

pub fn schema(db: &Connection) -> Result<(), String> {
    let existing = db.query(
        "SELECT name FROM sqlite_master WHERE type='table' AND name='datasets'",
        &[],
    )?;
    if !existing.is_empty()
        && !db
            .query("PRAGMA table_info(datasets)", &[])?
            .iter()
            .any(|row| row[1] == "kind")
    {
        return Err(
            "Native legacy dataset migration is not yet verified; project has not been modified"
                .into(),
        );
    }
    if !db
        .query(
            "SELECT name FROM sqlite_master WHERE type='table' AND name='raw_data'",
            &[],
        )?
        .is_empty()
        && (existing.is_empty()
            || db
                .query("SELECT COUNT(*) FROM datasets", &[])?
                .first()
                .is_some_and(|row| row[0] == 0))
    {
        return Err(
            "Native legacy raw_data conversion is not yet verified; project has not been modified"
                .into(),
        );
    }
    let tx = db.transaction()?;
    for sql in [
        "CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY,value TEXT)",
        "CREATE TABLE IF NOT EXISTS model_spec (id INTEGER PRIMARY KEY,spec_json TEXT,diagram_layout_json TEXT,updated_at TEXT,model_key TEXT UNIQUE)",
        "CREATE TABLE IF NOT EXISTS model_hypotheses (model_key TEXT NOT NULL,effect_key TEXT NOT NULL,label TEXT NOT NULL COLLATE NOCASE,hypothesis_json TEXT NOT NULL,PRIMARY KEY(model_key,effect_key),UNIQUE(model_key,label))",
        "CREATE TABLE IF NOT EXISTS results (id INTEGER PRIMARY KEY,algorithm TEXT,analysis_type TEXT,results_json TEXT,created_at TEXT,model_key TEXT,spec_json TEXT,diagram_layout_json TEXT,dataset_id TEXT,dataset_hash TEXT,spec_hash TEXT,params_json TEXT)",
        "CREATE TABLE IF NOT EXISTS snapshots (id TEXT PRIMARY KEY,name TEXT NOT NULL,description TEXT,algorithm TEXT NOT NULL,results_json TEXT NOT NULL,model_spec_json TEXT NOT NULL,diagram_layout_json TEXT NOT NULL,created_at TEXT NOT NULL,source_model_id TEXT)",
        "CREATE TABLE IF NOT EXISTS datasets (id TEXT PRIMARY KEY,name TEXT NOT NULL,parent_id TEXT,kind TEXT NOT NULL DEFAULT 'imported',derivation_json TEXT,n_rows INTEGER NOT NULL,n_cols INTEGER NOT NULL,hash TEXT NOT NULL,settings_json TEXT,created_at TEXT NOT NULL,data_groups_json TEXT)",
        "CREATE TABLE IF NOT EXISTS dataset_columns (dataset_id TEXT NOT NULL,name TEXT NOT NULL,role TEXT NOT NULL DEFAULT 'indicator',scale_min REAL,scale_max REAL,reverse_coded INTEGER NOT NULL DEFAULT 0,label TEXT,PRIMARY KEY(dataset_id,name))",
        "CREATE TABLE IF NOT EXISTS dataset_values (dataset_id TEXT PRIMARY KEY,values_json TEXT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS model_catalog (model_key TEXT PRIMARY KEY,name TEXT NOT NULL,model_type TEXT NOT NULL,dataset_id TEXT,position INTEGER NOT NULL DEFAULT 0,updated_at TEXT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS mga_reports (id TEXT PRIMARY KEY,report_type TEXT NOT NULL,title TEXT NOT NULL,model_key TEXT,dataset_id TEXT,spec_json TEXT,result_json TEXT NOT NULL,created_at TEXT NOT NULL)",
    ] {db.execute(sql,&[])?;}
    let ds_cols = db.query("PRAGMA table_info(datasets)", &[])?;
    if !ds_cols.iter().any(|row| row[1] == "data_groups_json") {
        db.execute("ALTER TABLE datasets ADD COLUMN data_groups_json TEXT", &[])?;
    }
    let cols = db.query("PRAGMA table_info(results)", &[])?;
    for column in [
        "analysis_type",
        "model_key",
        "spec_json",
        "diagram_layout_json",
        "dataset_id",
        "dataset_hash",
        "spec_hash",
        "params_json",
    ] {
        if !cols.iter().any(|row| row[1] == column) {
            db.execute(
                &format!("ALTER TABLE results ADD COLUMN {column} TEXT"),
                &[],
            )?;
        }
    }
    db.execute(
        "INSERT OR REPLACE INTO metadata(key,value) VALUES ('schema_version','2.0')",
        &[],
    )?;
    tx.commit()?;
    Ok(())
}

/// Development-only stateful interoperability scenario. Always owns an isolated
/// temporary directory; the protocol cannot select an existing user project.
pub fn scenario(timestamp: String, actions: Vec<Value>) -> Result<Value, String> {
    struct Directory(PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let directory = Directory(
        std::env::temp_dir().join(format!("statsem-native-store-{}", uuid::Uuid::new_v4())),
    );
    fs::create_dir(&directory.0).map_err(|e| e.to_string())?;
    let store = Store::with_timestamp(directory.0.join("project.stsm"), timestamp);
    let mut results = Vec::new();
    for action in actions {
        let key = action["model_id"].as_str();
        let result = match action["action"].as_str().unwrap_or("") {
            "create" => store.create(action["name"].as_str().unwrap_or("Study")),
            "metadata" => store.metadata(),
            "save_model" => store.save_model(&action["spec"], &action["diagram_layout"], key),
            "load_model" => store.load_model(key),
            "rename_model" => store.rename_model(
                key.unwrap_or("default"),
                action["name"].as_str().unwrap_or(""),
            ),
            "duplicate_model" => store.duplicate_model(
                action["source"].as_str().unwrap_or("default"),
                action["target"].as_str().unwrap_or("copy"),
            ),
            "save_results" => serde_json::from_value(action.clone())
                .map_err(|e| e.to_string())
                .and_then(|o| store.save_results(o)),
            "save_snapshot" => serde_json::from_value(action.clone())
                .map_err(|e| e.to_string())
                .and_then(|o| store.save_snapshot(o)),
            "list_snapshots" => store.list_snapshots(),
            "get_snapshot" => store.snapshot(action["id"].as_str().unwrap_or("")),
            "delete_snapshot" => store.delete_snapshot(action["id"].as_str().unwrap_or("")),
            "model_from_snapshot" => store.model_from_snapshot(
                action["id"].as_str().unwrap_or(""),
                key.unwrap_or("copy"),
                action["name"].as_str().unwrap_or("Copy"),
            ),
            "load_results" => store.load_results(
                action["algorithm"].as_str().unwrap_or("pls"),
                key,
                action["analysis_type"].as_str(),
            ),
            _ => Err("Unsupported project scenario action".into()),
        };
        results.push(result.unwrap_or_else(|error| json!({"error":error})));
    }
    Ok(json!(results))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hypotheses_persist_with_models_and_snapshots() {
        let directory = std::env::temp_dir().join(format!("statsem-hypotheses-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("study.stsm"));
        store.create("Study").unwrap();
        let path = r#"["path","A","B"]"#;
        let indirect = r#"["indirect","A","M","B"]"#;
        let entry = json!({"label":"H1","statement":"A predicts B","direction":"+","decision":"supported","evidence":"test"});
        store.save_model(&json!({"name":"Model"}), &Value::Null, Some("model")).unwrap();
        store.save_hypothesis("model", path, &entry).unwrap();
        assert!(store.save_hypothesis("model", indirect, &entry).is_err());
        assert!(store.hypotheses("other").unwrap().as_object().unwrap().is_empty());
        store.rename_model("model", "Renamed").unwrap();
        assert_eq!(store.hypotheses("model").unwrap()[path], entry);
        store.duplicate_model("model", "copy").unwrap();
        assert_eq!(store.hypotheses("copy").unwrap()[path], entry);
        let snapshot = store.save_snapshot(Snapshot {
            name: "Original run".into(),
            spec: json!({"name":"Model"}),
            results: json!({"_statsemHypotheses": store.hypotheses("model").unwrap()}),
            ..Default::default()
        }).unwrap();
        store.save_hypothesis("model", path, &Value::Null).unwrap();
        assert!(store.hypotheses("model").unwrap().as_object().unwrap().is_empty());
        let snapshot_id = snapshot["id"].as_str().unwrap();
        store.model_from_snapshot(snapshot_id, "restored", "Restored").unwrap();
        assert_eq!(store.hypotheses("restored").unwrap()[path], entry);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn dataset_statistics_are_isolated_and_recoverable() {
        let directory = std::env::temp_dir().join(format!("statsem-dataset-results-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("study.stsm")); store.create("Test").unwrap();
        for (id, dataset) in [("first", "a"), ("second", "a"), ("other", "b")] {
            store.save_results(Results { algorithm: "dataset_statistics".into(), analysis_type: id.into(), dataset_id: Some(dataset.into()), model_id: Some(format!("dataset:{dataset}")), results: json!({"result":id}), ..Default::default() }).unwrap();
        }
        let runs=store.list_dataset_statistics("a").unwrap();
        assert_eq!(runs.as_array().unwrap().len(), 2);
        assert_eq!(runs[0]["data"]["result"], "second");
        assert_eq!(runs[1]["data"]["result"], "first");
        assert!(store.list_analysis_types(Some("dataset:a")).unwrap().is_empty());
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn snapshot_retains_selected_analysis_and_calculation_model() {
        let directory = std::env::temp_dir().join(format!("statsem-analysis-snapshot-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("model.stsm"));
        store.create("Test").unwrap();
        let saved = store.save_snapshot(Snapshot {
            name: "PCA snapshot".into(),
            algorithm: "pca".into(),
            results: json!({"_statsemAnalysisSnapshot":{"id":"pca","data":{"constructs":[{"id":"A"}]}}}),
            spec: json!({"constructs":[{"id":"A"}]}),
            diagram_layout: json!({"nodes":[{"id":"A"}]}),
            ..Default::default()
        }).unwrap();
        let snapshot = store.snapshot(saved["id"].as_str().unwrap()).unwrap();
        assert_eq!(snapshot["algorithm"], "pca");
        assert_eq!(snapshot["results"]["_statsemAnalysisSnapshot"]["data"]["constructs"][0]["id"], "A");
        assert_eq!(snapshot["spec"]["constructs"][0]["id"], "A");
        assert_eq!(snapshot["diagram_layout"]["nodes"][0]["id"], "A");
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn calculation_variants_are_separate_and_listed_newest_first() {
        let directory = std::env::temp_dir().join(format!("statsem-calculation-list-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("model.stsm"));
        store.create("Test").unwrap();
        let kinds = ["pls", "_saved_consistent_pls", "_saved_bootstrap", "_saved_consistent_bootstrap", "cta", "ipma", "predict", "pca", "_saved_mga", "_saved_consistent_mga", "_saved_permutation", "_saved_consistent_permutation"];
        for kind in kinds {
            store.save_results(Results { analysis_type: kind.into(), results: json!({"kind":kind}), ..Default::default() }).unwrap();
        }
        let expected: Vec<String> = kinds.iter().rev().map(|kind| (*kind).into()).collect();
        assert_eq!(store.list_analysis_types(Some("default")).unwrap(), expected);
        for kind in kinds {
            assert_eq!(store.load_results("pls", Some("default"), Some(kind)).unwrap()["results"]["kind"], kind);
        }
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn replacing_active_results_preserves_prior_calculation_and_metadata() {
        let directory = std::env::temp_dir().join(format!("statsem-result-history-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("model.stsm"));
        store.create("Test").unwrap();
        store.save_results(Results { results: json!({"paths": [1]}), spec: json!({"name":"base"}), ..Default::default() }).unwrap();
        store.save_results(Results { results: json!({"bootstrap": {"samples": 500}}), ..Default::default() }).unwrap();
        store.save_results(Results { results: json!({"is_mga": true, "mga_type": "permutation"}), ..Default::default() }).unwrap();
        let base = store.load_results("pls", Some("default"), Some("_saved_pls")).unwrap();
        let bootstrap = store.load_results("pls", Some("default"), Some("_saved_bootstrap")).unwrap();
        assert_eq!(base["results"]["paths"], json!([1]));
        assert_eq!(base["spec"]["name"], "base");
        assert_eq!(bootstrap["results"]["bootstrap"]["samples"], 500);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn renaming_dataset_preserves_values_and_metadata() {
        let directory = std::env::temp_dir().join(format!("statsem-dataset-rename-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("model.stsm"));
        store.create("Test").unwrap();
        store.save_dataset(Dataset { id: Some("grouped".into()), name: "Before".into(), columns: vec!["x".into()], rows: vec![vec![json!(3.5)]], parent_id: Some("parent".into()), kind: "derived".into(), derivation: json!({"operation":"filter"}), settings: json!({"key":"value"}), data_groups: Value::Null }).unwrap();
        store.rename_dataset("grouped", "After").unwrap();
        let saved = store.dataset(Some("grouped")).unwrap();
        assert_eq!(saved["name"], "After");
        assert_eq!(saved["rows"], json!([[3.5]]));
        assert_eq!(saved["kind"], "derived");
        assert_eq!(saved["derivation"]["operation"], "filter");
        assert_eq!(saved["settings"]["key"], "value");
        assert!(store.rename_dataset("missing", "Name").is_err());
        assert!(store.rename_dataset("grouped", "  ").is_err());
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn saving_an_analysis_preserves_legacy_untyped_base_results() {
        let directory = std::env::temp_dir().join(format!("statsem-result-legacy-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let store = Store::new(directory.join("model.stsm"));
        store.create("Test").unwrap();
        let db = store.connect().unwrap();
        db.execute(
            "INSERT INTO results(algorithm,analysis_type,results_json,model_key) VALUES ('pls',NULL,?,'default')",
            &[json!("{\"kind\":\"legacy-base\"}")],
        ).unwrap();
        drop(db);
        store.save_results(Results { analysis_type: "predict".into(), results: json!({"kind":"prediction"}), ..Default::default() }).unwrap();
        let base = store.load_results("pls", Some("default"), Some("pls")).unwrap();
        assert_eq!(base["results"]["kind"], "legacy-base");
        assert_eq!(store.list_analysis_types(Some("default")).unwrap(), vec!["predict", "pls"]);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn unsupported_legacy_conversion_does_not_modify_the_original_file() {
        let directory =
            std::env::temp_dir().join(format!("statsem-legacy-check-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("legacy.stsm");
        let db = Connection::open(&path, true).unwrap();
        db.execute("CREATE TABLE raw_data(x REAL)", &[]).unwrap();
        db.execute("INSERT INTO raw_data VALUES (3.5)", &[])
            .unwrap();
        drop(db);
        let before = fs::read(&path).unwrap();
        assert!(Store::new(&path)
            .metadata()
            .unwrap_err()
            .contains("not yet verified"));
        assert_eq!(before, fs::read(&path).unwrap());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn tilde_and_legacy_src_tauri_paths_resolve_to_home_directory() {
        let home = user_home_dir().expect("home dir should exist");
        let canonical_home = canonicalize_or_normalize(&home);

        assert_eq!(resolve_user_path("~").unwrap(), canonical_home);
        assert_eq!(
            resolve_user_path("~/StatSEM/Workspaces/final").unwrap(),
            canonical_home.join("StatSEM/Workspaces/final")
        );
        assert_eq!(
            resolve_user_path("~//StatSEM/Workspaces/final").unwrap(),
            canonical_home.join("StatSEM/Workspaces/final")
        );
        assert_eq!(
            resolve_user_path("/tmp/repo/src-tauri/~/StatSEM/Workspaces/final").unwrap(),
            canonical_home.join("StatSEM/Workspaces/final")
        );
    }

    #[test]
    fn store_rejects_unexpanded_tilde_components() {
        let bad = Store {
            path: PathBuf::from("/tmp/src-tauri/~/StatSEM/study.stsm"),
            fixed_time: None,
        };
        assert!(bad.create("Study").unwrap_err().contains("Unexpanded '~'"));
    }

    #[test]
    fn non_destructive_migration_copies_pls_without_journals_or_source_deletion() {
        let directory =
            std::env::temp_dir().join(format!("statsem-migrate-test-{}", uuid::Uuid::new_v4()));
        let legacy_ws = directory.join("src-tauri/~/StatSEM/Workspaces/demo");
        let target_ws = directory.join("home/StatSEM/Workspaces/demo");
        fs::create_dir_all(legacy_ws.join("Archive")).unwrap();
        fs::write(legacy_ws.join("workspace.json"), br#"{"name":"demo"}"#).unwrap();
        let src_pls = legacy_ws.join("Demo.stsm");
        {
            let db = Connection::open(&src_pls, true).unwrap();
            schema(&db).unwrap();
            db.execute(
                "INSERT OR REPLACE INTO metadata(key,value) VALUES ('name','Demo')",
                &[],
            )
            .unwrap();
        }
        fs::write(legacy_ws.join("Demo.stsm-journal"), b"stale").unwrap();

        copy_dir_without_journals(&legacy_ws, &target_ws).unwrap();

        assert!(legacy_ws.join("Demo.stsm").exists());
        assert!(legacy_ws.join("Demo.stsm-journal").exists());
        assert!(target_ws.join("workspace.json").exists());
        assert!(target_ws.join("Archive").is_dir());
        assert!(target_ws.join("Demo.stsm").is_file());
        assert!(!target_ws.join("Demo.stsm-journal").exists());
        let meta = Store::new(target_ws.join("Demo.stsm")).metadata().unwrap();
        assert_eq!(meta["name"], "Demo");
        fs::remove_dir_all(directory).unwrap();
    }
}


fn vacuum_into(db: &Connection, destination: &Path) -> Result<(), String> {
    if destination.exists() {
        return Err("Destination study file already exists".into());
    }
    let target = destination.to_str().ok_or("Study path is not valid UTF-8")?;
    db.execute("VACUUM INTO ?", &[json!(target)]).map(|_| ())
}

/// Tables a study file may contain. Anything else means it is not a StatSEM study.
const STUDY_TABLES: &[&str] = &[
    "metadata", "model_spec", "model_hypotheses", "results", "snapshots", "datasets",
    "dataset_columns", "dataset_values", "mga_reports", "model_catalog",
];

/// Checks an untrusted file before it is imported: SQLite signature, structural
/// integrity, the expected StatSEM tables only, and no triggers or views (which
/// could run SQL when the study is later written).
pub fn validate_study_file(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let meta = fs::symlink_metadata(path).map_err(|_| "Study file not found".to_string())?;
    if !meta.is_file() {
        return Err("The selected item is not a study file".into());
    }
    let mut header = [0u8; 16];
    fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|_| "This file is not a StatSEM study".to_string())?;
    if &header != b"SQLite format 3\0" {
        return Err("This file is not a StatSEM study".into());
    }
    let db = Connection::open_read_only(path)?;
    let check = db.query("PRAGMA quick_check", &[])?;
    if check.len() != 1 || check[0][0] != "ok" {
        return Err("The study file is damaged and cannot be imported".into());
    }
    let objects = db.query("SELECT type,name FROM sqlite_master", &[])?;
    let mut tables = Vec::new();
    for row in &objects {
        let (kind, name) = (row[0].as_str().unwrap_or(""), row[1].as_str().unwrap_or(""));
        match kind {
            "table" if name.starts_with("sqlite_") => {}
            "table" if STUDY_TABLES.contains(&name) => tables.push(name.to_owned()),
            "index" => {}
            _ => return Err("The study file contains unexpected content and was not imported".into()),
        }
    }
    for required in ["metadata", "model_spec", "datasets"] {
        if !tables.iter().any(|t| t == required) {
            return Err("This file is not a StatSEM study".into());
        }
    }
    Ok(())
}

/// Copies a validated study into place as a fresh, compact file and upgrades its schema.
pub fn import_study_copy(source: &Path, destination: &Path) -> Result<Store, String> {
    validate_study_file(source)?;
    let db = Connection::open_read_only(source)?;
    vacuum_into(&db, destination)?;
    drop(db);
    let store = Store::new(destination);
    if let Err(error) = store.metadata() {
        let _ = fs::remove_file(destination);
        return Err(error);
    }
    Ok(store)
}
