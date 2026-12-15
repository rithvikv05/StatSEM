#![no_main]
//! Untrusted archives: detection and import must fail cleanly and never write
//! outside the target workspace.
use std::sync::OnceLock;
static WORKSPACE: OnceLock<std::path::PathBuf> = OnceLock::new();
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let root = WORKSPACE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("statsem-fuzz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("workspace.json"), br#"{"name":"F","projects":[],"archived_projects":[]}"#).unwrap();
        dir
    });
    let input = root.join("input.zip");
    std::fs::write(&input, data).unwrap();
    let _ = statsem_engine::study_io::detect(&input);
    if let Ok(result) = statsem_engine::study_io::import_study_zip(&input, root) {
        if let Some(path) = result["project_path"].as_str() {
            assert!(std::path::Path::new(path).starts_with(root));
            let _ = std::fs::remove_file(path);
        }
        std::fs::write(root.join("workspace.json"), br#"{"name":"F","projects":[],"archived_projects":[]}"#).unwrap();
    }
});
