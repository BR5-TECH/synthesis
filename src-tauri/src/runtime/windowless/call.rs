//! Run a command of the application with no page that calls it.

use serde_json::Value;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponse, InvokeResponseBody};
use tauri::Manager;

use crate::runtime::{AppHandle, AppRuntime};

/// The hidden window with a label. It is made at its first use.
pub fn view(app: &AppHandle, label: &str) -> Option<tauri::Webview<AppRuntime>> {
    let there = || app.get_webview_window(label).map(|window| window.as_ref().clone());
    there().or_else(|| {
        let made = tauri::WebviewWindowBuilder::new(app, label, Default::default()).build();
        // Two first commands of a window arrive together.
        made.ok().map(|window| window.as_ref().clone()).or_else(there)
    })
}

type Respond = Box<dyn FnOnce(Result<InvokeResponseBody, Value>) + Send>;

/// Run a command as if the window `label` called it. `respond` gets the answer,
/// or the error of the command.
pub fn call(
    app: &AppHandle,
    label: &str,
    cmd: &str,
    body: InvokeBody,
    headers: Vec<(String, String)>,
    respond: Respond,
) {
    if let Some(run) = prepare(app, label, cmd, body, headers, respond) {
        // A command with no thread of its own blocks this one.
        tauri::async_runtime::spawn_blocking(run);
    }
}

/// RNC-FR-OZKD: run a command to its end on this thread. It must be one with work
/// of constant time (CEX-FR-VWRP).
pub fn call_now(
    app: &AppHandle,
    label: &str,
    cmd: &str,
    body: InvokeBody,
    headers: Vec<(String, String)>,
    respond: Respond,
) {
    if let Some(run) = prepare(app, label, cmd, body, headers, respond) {
        run();
    }
}

fn prepare(
    app: &AppHandle,
    label: &str,
    cmd: &str,
    body: InvokeBody,
    headers: Vec<(String, String)>,
    respond: Respond,
) -> Option<impl FnOnce() + Send + 'static> {
    let Some(view) = view(app, label) else {
        respond(Err(Value::String("environment_failed: The service is not ready.".to_string())));
        return None;
    };
    let mut map = tauri::http::HeaderMap::new();
    for (name, value) in headers {
        let name = tauri::http::HeaderName::try_from(name);
        let value = tauri::http::HeaderValue::try_from(value);
        if let (Ok(name), Ok(value)) = (name, value) {
            map.insert(name, value);
        }
    }
    let request = tauri::webview::InvokeRequest {
        cmd: cmd.to_string(),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "tauri://localhost".parse().expect("a valid address"),
        body,
        headers: map,
        invoke_key: app.invoke_key().to_string(),
    };
    Some(move || {
        view.on_message(
            request,
            Box::new(move |_, _, response, _, _| {
                respond(match response {
                    InvokeResponse::Ok(body) => Ok(body),
                    InvokeResponse::Err(error) => Err(error.0),
                });
            }),
        );
    })
}
