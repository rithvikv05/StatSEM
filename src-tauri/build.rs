fn main() {
    if cfg!(debug_assertions) {
        // Tauri starts the frontend once per dev session. Rebuild the engine
        // on app recompiles so a hot-reloaded frontend can use new routes.
        let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
            .join("../backend-rust");
        for path in ["src", "Cargo.toml", "Cargo.lock"] {
            println!("cargo:rerun-if-changed={}", root.join(path).display());
        }
        let status = std::process::Command::new(std::env::var_os("CARGO").unwrap())
            .args(["build", "--release", "--locked", "--manifest-path"])
            .arg(root.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(root.join("target"))
            .status()
            .expect("Could not start the StatSEM backend build");
        assert!(status.success(), "Could not build the StatSEM backend");
    }
    tauri_build::build()
}
