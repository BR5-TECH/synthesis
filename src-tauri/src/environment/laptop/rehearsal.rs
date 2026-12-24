//! A laptop with no window, for the tests of the crate `host/`. It has the same
//! state, commands, and routes as the application.

use std::path::Path;

use serde_json::Value;
use tauri::ipc::{InvokeBody, InvokeResponseBody};
pub use tauri::Listener;

use super::reach::Machines;
use crate::runtime::windowless::call::{call, call_now, view};
use crate::runtime::{AppHandle, AppRuntime};
use crate::secret_vault::VaultBackend;

pub type App = tauri::App<AppRuntime>;
type OnOutput = Box<dyn Fn(&str, u32, &InvokeResponseBody) + Send + Sync>;

/// Make the laptop. All its files are below `home`.
pub fn laptop(
    home: &Path,
    vault: Box<dyn VaultBackend>,
    machines: Box<dyn Machines>,
    on_output: OnOutput,
) -> App {
    crate::fs::use_service_home(home.to_path_buf());
    crate::secret_vault::install_global(vault);
    // On macOS a menu needs the main thread, which a test does not have.
    let builder = tauri::Builder::<AppRuntime>::new()
        .enable_macos_default_menu(false)
        .channel_interceptor(move |view, channel, _index, body: &InvokeResponseBody| {
            on_output(view.label(), channel.0, body);
            true
        });
    let app = crate::assembly::with_state(builder)
        .invoke_handler(super::routes::route(crate::commands()))
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .expect("a laptop with no window");
    crate::assembly::start_services(app.handle());
    super::of(app.handle()).use_machines(machines);
    super::install(app.handle());
    app
}

/// Open a window, so that it can hear events and streams.
pub fn open_window(app: &AppHandle, label: &str) {
    view(app, label).expect("a hidden window");
}

/// Call a command that keeps its order, on this thread as a page does. The answer
/// comes later.
pub fn start(
    app: &AppHandle,
    label: &str,
    cmd: &str,
    args: Value,
) -> tokio::sync::oneshot::Receiver<Result<(), Value>> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let respond = move |answer: Result<InvokeResponseBody, Value>| {
        let _ = sender.send(answer.map(|_| ()));
    };
    call_now(app, label, cmd, InvokeBody::Json(args), Vec::new(), Box::new(respond));
    receiver
}

/// Call a command as the page of a window does.
pub async fn invoke(app: &AppHandle, label: &str, cmd: &str, args: Value) -> Result<Value, Value> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    call(
        app,
        label,
        cmd,
        InvokeBody::Json(args),
        Vec::new(),
        Box::new(move |answer| {
            let _ = sender.send(answer);
        }),
    );
    match receiver.await.expect("each command answers")? {
        InvokeResponseBody::Json(text) => Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
        InvokeResponseBody::Raw(bytes) => Ok(Value::from(bytes)),
    }
}
