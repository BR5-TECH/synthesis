//! The service of an environment.

use tauri::Manager;

use crate::runtime::AppRuntime;

/// The backend with no window.
pub fn build() -> tauri::App<AppRuntime> {
    crate::embeddings::pin_model_cache_environment();
    let app = crate::assembly::with_state(tauri::Builder::<AppRuntime>::new())
        .invoke_handler(crate::commands())
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .expect("the backend of the service");
    crate::assembly::start_services(app.handle());
    app
}

pub fn main() -> i32 {
    let app = build();
    println!("windows: {}", app.webview_windows().len());
    0
}
