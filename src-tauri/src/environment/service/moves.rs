//! The part of the service in the move of a project (`PMV-project-move.md`).

use std::sync::Arc;

use serde::Serialize as _;
use serde_json::Value;
use tauri::ipc::InvokeBody;

use super::hub::{Hub, Outcome};
use crate::project_move::ops::{self, Answer, ARGS_HEADER};
use crate::project_move::{MoveError, ERR_FAILED};

pub async fn run(
    hub: &Arc<Hub>,
    cmd: &str,
    body: InvokeBody,
    headers: Vec<(String, String)>,
) -> Outcome {
    let (args, part) = match body {
        InvokeBody::Json(args) => (args, Vec::new()),
        InvokeBody::Raw(part) => {
            let args = headers.iter().find(|(name, _)| name == ARGS_HEADER);
            let args = args.and_then(|(_, text)| serde_json::from_str(text).ok());
            (args.unwrap_or(Value::Null), part)
        }
    };
    let done = match hub.app().cloned() {
        None => Err(MoveError::new(ERR_FAILED, "The service is not ready.")),
        Some(app) => {
            if cmd == "prepare_move" {
                close_rested(hub, &app, &args).await;
            }
            if cmd == "check_move" || (cmd == "hold_move" && args["on"] == Value::Bool(true)) {
                open_rested(hub, &app, &args).await;
            }
            ops::run(&app, cmd, args, part).await
        }
    };
    match done {
        Ok(Answer::Json(value)) => super::hub::answer(&value),
        Ok(Answer::Bytes(bytes)) => Ok((true, bytes)),
        Err(error) => {
            hub.log("a step of a project move failed", cmd, &error.logged());
            Err(error.serialize(serde_json::value::Serializer).unwrap_or(Value::Null))
        }
    }
}

/// How long a project that opens now can take to mount the branch of its drafts.
const DRAFTS_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long the copy on this host can take to end a short operation.
const REST_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// A project that no laptop shows can be closed, because it rested or the service
/// started again. The move opens it, and it closes again as each one that rests.
async fn open_rested(hub: &Arc<Hub>, app: &crate::runtime::AppHandle, args: &Value) {
    let Some(project) = args["project"].as_str() else { return };
    // Where it does not open, the step says that it is closed.
    if !matches!(hub.open_for_move(project).await, Ok(true)) {
        return;
    }
    let ends = tokio::time::Instant::now() + DRAFTS_WAIT;
    while tokio::time::Instant::now() < ends {
        let args = serde_json::json!({ "project": project });
        let Ok(Answer::Json(check)) = ops::run(app, "check_move", args, Vec::new()).await else {
            return;
        };
        let blockers = check["blockers"].as_array().cloned().unwrap_or_default();
        if !blockers.iter().any(|one| one["kind"] == "drafts_migration") {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}

/// The copy on this host is open for its runs. With no laptop in it, it closes for
/// the move, which refuses a copy with work.
async fn close_rested(hub: &Arc<Hub>, app: &crate::runtime::AppHandle, args: &Value) {
    let Ok(manifest) = serde_json::from_value(args["manifest"].clone()) else { return };
    if args["newFolder"] == Value::Bool(true) {
        return;
    }
    let peer = args["peer"].as_str().unwrap_or_default();
    let Some(path) = crate::project_move::copy_here(app, &manifest, peer) else { return };
    let project = path.to_string_lossy().into_owned();
    let ends = tokio::time::Instant::now() + REST_WAIT;
    while !hub.shows(&project) && !super::work::has_long_work(app, &project) {
        // An update of an index, for example, ends by itself.
        let is_busy = super::work::in_progress(hub).contains(&project);
        if !is_busy || tokio::time::Instant::now() >= ends {
            let _ = hub.stop_project(&project).await;
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}
