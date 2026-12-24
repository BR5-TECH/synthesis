//! The Tauri commands of the plan proposals (`MPR-map-plan-proposals.md`,
//! Contract surface). Each command body is a function of this module that a
//! test calls on a mock application.

use super::edits::RowEdits;
use super::errors::error;
use super::model::{MapPlanError, MapPlanProposal};
use super::recording::open_store;
use super::{deciding, rules, store};
use crate::project_scope::context::JoinLogged as _;

/// MPR-FR-TQVZ, `"list map plan proposals (discussion id)"`: the proposals of the
/// Map discussion, oldest first, each row with its `blocked_by` (MPR-FR-YLKL).
pub fn list_proposals<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
) -> Result<Vec<MapPlanProposal>, MapPlanError> {
    let store = open_store(app).inspect_err(|e| {
        super::errors::log_operation(app, true, "list", "refused", "", &e.code);
    })?;
    Ok(store::read_for(&store, discussion_id).into_iter().map(rules::with_blocks).collect())
}

/// MPR-FR-NXDX: the proposals of a Map discussion from a comments store, oldest
/// first, each row with its `blocked_by`. A store that holds none gives none.
pub fn proposals_in(store: &crate::fs::RootFs, discussion_id: &str) -> Vec<MapPlanProposal> {
    store::read_for(store, discussion_id).into_iter().map(rules::with_blocks).collect()
}

/// `"list map plan proposals (discussion id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_map_plan_proposals(
    app: crate::runtime::AppHandle,
    discussion_id: String,
) -> Result<Vec<MapPlanProposal>, MapPlanError> {
    list_proposals(&app, &discussion_id)
}

/// `"accept map plan row (discussion id, proposal id, row key)"`. The body can
/// make GitHub requests, so it runs off the window thread.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn accept_map_plan_row(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
    row_key: String,
    edits: Option<RowEdits>,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || {
        deciding::accept_row_with_edits(
            &app,
            &discussion_id,
            &proposal_id,
            &row_key,
            edits.as_ref(),
        )
    })
    .await
}

/// `"read map plan catalog"` (MPR-FR-CTLG): the lists from which an edit chooses
/// its values. It changes nothing.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn read_map_plan_catalog(
    app: crate::runtime::AppHandle,
) -> Result<super::catalog::PlanCatalogAnswer, MapPlanError> {
    read_catalog(app).await
}

/// MPR-FR-CTLG, MPR-FR-MYVF: the body of `"read map plan catalog"`.
pub async fn read_catalog<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<super::catalog::PlanCatalogAnswer, MapPlanError> {
    let worker = app.clone();
    let file = crate::project_scope::context::spawn_blocking(move || {
        super::catalog::catalog_blocking(&worker)
    })
    .await
    .join_logged(&crate::logging::Unpublished, "map_plan::read_catalog")
    .map_err(|_| error("store_unavailable", "The operation stopped unexpectedly."))??;
    if let Some(file) = file {
        return Ok(super::catalog::PlanCatalogAnswer::File(file));
    }
    crate::delivery::github::plan_reads::map_plan_catalog(app)
        .await
        .map(super::catalog::PlanCatalogAnswer::Github)
        .map_err(|e| error(&e.code, &e.message))
}

/// `"reject map plan row (discussion id, proposal id, row key)"`.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn reject_map_plan_row(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
    row_key: String,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || deciding::reject_row(&app, &discussion_id, &proposal_id, &row_key)).await
}

/// `"reopen map plan row (discussion id, proposal id, row key)"` (MPR-FR-MVRX).
/// It needs no network, but it waits for a decision that runs.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn reopen_map_plan_row(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
    row_key: String,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || deciding::reopen_row(&app, &discussion_id, &proposal_id, &row_key)).await
}

/// `"retry map plan row (discussion id, proposal id, row key)"` (MPR-FR-SKZQ).
/// The body makes GitHub requests, so it runs off the window thread.
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn retry_map_plan_row(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
    row_key: String,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || deciding::retry_row(&app, &discussion_id, &proposal_id, &row_key)).await
}

/// `"request map plan reprepare (discussion id, proposal id)"` (MPR-FR-GIJN).
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn request_map_plan_reprepare(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || deciding::request_reprepare(&app, &discussion_id, &proposal_id)).await
}

async fn run_off_thread<F>(work: F) -> Result<MapPlanProposal, MapPlanError>
where
    F: FnOnce() -> Result<MapPlanProposal, MapPlanError> + Send + 'static,
{
    crate::project_scope::context::spawn_blocking(work)
        .await
        .join_logged(&crate::logging::Unpublished, "map_plan::run_off_thread")
        .map_err(|_| error("store_unavailable", "The operation stopped unexpectedly."))?
}
