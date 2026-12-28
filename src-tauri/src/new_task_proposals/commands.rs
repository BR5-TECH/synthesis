//! The operations the frontend invokes about a decomposition (DCP contract
//! surface, "New-task proposals").

use serde::Serialize;
use tauri::State;

use crate::comments;
use crate::global_settings::GlobalSettingsStore;
use crate::project::ProjectState;

use super::*;

/// The answer of `"load new task proposal body"`.
#[derive(Debug, Clone, Serialize)]
pub struct NewTaskBody {
    pub body: String,
}

/// DCP-FR-ZDSP: every new-task proposal of the task, newest first.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_new_task_proposals(
    task_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<NewTaskProposal>, String> {
    let root = project.require_synthesis_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    list_impl(&root, &task_id)
}

/// DCP contract surface: the proposed body as it stands.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_new_task_proposal_body(
    proposal_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<NewTaskBody, String> {
    let root = project.require_synthesis_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    Ok(NewTaskBody { body: load_body_impl(&root, &proposal_id)? })
}

fn decide_command<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    decision: NewTaskDecision,
    feedback: Option<String>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<NewTaskDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    let repo_store = project.require_store()?;
    let by = comments::acting_participant(&store, &project)?;
    decide_new_task_in_process(
        &app,
        &root,
        &repo_store,
        &proposal_id,
        decision,
        feedback.as_deref(),
        &by,
    )
}

/// DCP-FR-KOOA: accept one new-task proposal and create its task.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_new_task_proposal<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    feedback: Option<String>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<NewTaskDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    decide_command(app, proposal_id, NewTaskDecision::Accept, feedback, store, project)
}

/// DCP-FR-FZEP: reject one new-task proposal; nothing is created.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn reject_new_task_proposal<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    feedback: Option<String>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<NewTaskDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    decide_command(app, proposal_id, NewTaskDecision::Reject, feedback, store, project)
}

/// DCP-FR-VLLP: the author ends the decomposition.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn confirm_task_decomposition<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    task_id: String,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<tasks::TaskRecord, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())?;
    let repo_store = project.require_store()?;
    let by = comments::acting_participant(&store, &project)?;
    confirm_decomposition_impl(&app, &root, &repo_store, &task_id, &by, None)
}
