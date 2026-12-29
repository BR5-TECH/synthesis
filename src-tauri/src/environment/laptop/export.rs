//! A file that the author saves on the laptop from a project of an environment
//! (RNC-FR-FILE). The service writes it into a folder of its own, and the laptop
//! takes it from there to the place that the author chose.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::ipc::InvokeResponseBody;
use tauri::Manager;

use super::Environments;

fn failed(message: &str) -> Value {
    Value::String(format!("environment_failed: {message}"))
}

const TAKE: &str = "take_environment_export";

/// Run an export command. `field` is the argument that names the file.
pub async fn run(
    all: &Arc<Environments>,
    to: &str,
    label: &str,
    cmd: &str,
    mut args: Value,
    field: &str,
) -> Result<InvokeResponseBody, Value> {
    let chosen = args[field].as_str().unwrap_or_default().to_string();
    let name = Path::new(&chosen)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| failed("The chosen place names no file."))?;
    let environment = all.environment(to);
    let ask = |cmd: &'static str, args: Value| environment.ask_for(label, cmd, args);
    let folder = ask("make_environment_export", json!({})).await.map_err(Value::String)?;
    // The host has Linux or macOS, whatever this computer has.
    let there = format!("{}/{name}", folder.as_str().unwrap_or_default());
    args[field] = json!(there);
    let mut answer = match environment.ask_for(label, cmd, args).await {
        Ok(answer) => answer,
        Err(error) => {
            // The host keeps no part of a file.
            let _ = environment.ask_for(label, TAKE, json!({ "path": there })).await;
            // A typed error of the command came as text.
            return Err(serde_json::from_str(&error).unwrap_or(Value::String(error)));
        }
    };
    let taken = environment
        .link
        .request(label, TAKE, Vec::new(), false, json!({ "path": there }).to_string().into_bytes())
        .await
        .map_err(|error| Value::String(error.wire()))?;
    if !taken.ok {
        return Err(failed("The file did not come from the host."));
    }
    let app = all.app();
    let access = app
        .state::<crate::fs::FsAccessState>()
        .get()
        .ok_or_else(|| failed("The file cannot be written here."))?;
    let place = crate::fs::UserChosenPath::from_frontend_response(Path::new(&chosen))
        .ok_or_else(|| failed("The chosen place is not usable."))?;
    access
        .write_bytes_at_user_choice(&place, &taken.body)
        .map_err(|error| failed(&format!("The file cannot be written here. {error}")))?;
    // The place on the host means nothing to the author.
    for field in ["destination", "path"] {
        if answer.get(field).is_some() {
            answer[field] = json!(chosen);
        }
    }
    Ok(InvokeResponseBody::Json(answer.to_string()))
}
