mod backend_runner;
#[path = "../../backend-rust/src/external_url.rs"]
mod external_url;
#[path = "../../backend-rust/src/license_token.rs"]
mod license_token;
mod subscription;
#[cfg(target_os = "macos")]
mod macos_titlebar;

use tauri::Manager;

#[tauri::command]
fn desktop_platform() -> &'static str {
    std::env::consts::OS
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    external_url::open_external(&url)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window("main") {
                macos_titlebar::install(&window)?;
            }

            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            backend_runner::start_backend(app.handle()).map_err(std::io::Error::other)?;
            // Loads the cached license (works offline), tells the engine, then
            // keeps checking in the background.
            subscription::init(app.handle()).map_err(std::io::Error::other)?;

            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .on_page_load(|webview, payload| {
            #[cfg(target_os = "macos")]
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                if let Some(window) = webview.app_handle().get_webview_window(webview.label()) {
                    macos_titlebar::sync(window);
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (webview, payload);
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                #[cfg(target_os = "macos")]
                macos_titlebar::remove(window);
                // If all windows are closed, terminate backend child process
                if window.app_handle().webview_windows().is_empty() {
                    backend_runner::stop_backend();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            backend_runner::backend_session,
            desktop_platform,
            open_url,
            subscription::subscription_status,
            subscription::subscription_sign_in,
            subscription::subscription_cancel_sign_in,
            subscription::subscription_refresh,
            subscription::subscription_sign_out,
            subscription::subscription_open_page,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
