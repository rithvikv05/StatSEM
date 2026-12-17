/// Compile-time subscription settings (see src/subscription/config.rs).
const RELEASE_SETTINGS: [&str; 3] = ["STATSEM_LICENSE_PUBLIC_KEY", "STATSEM_API_URL", "STATSEM_WEB_URL"];

fn main() {
    for name in RELEASE_SETTINGS {
        println!("cargo:rerun-if-env-changed={name}");
    }
    println!("cargo:rerun-if-env-changed=STATSEM_ALLOW_DEV_LICENSING");
    // A release that silently fell back to the development server and key
    // would lock every user out. Refuse to build it unless asked explicitly.
    let missing: Vec<_> = RELEASE_SETTINGS
        .iter()
        .filter(|name| std::env::var(name).map_or(true, |v| v.trim().is_empty()))
        .collect();
    if !cfg!(debug_assertions)
        && !missing.is_empty()
        && std::env::var("STATSEM_ALLOW_DEV_LICENSING").map_or(true, |v| v != "1")
    {
        panic!(
            "Release builds need the production subscription settings: {missing:?}. \
             See docs/SUBSCRIPTIONS.md. To build a release against the local development \
             server instead, set STATSEM_ALLOW_DEV_LICENSING=1."
        );
    }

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
