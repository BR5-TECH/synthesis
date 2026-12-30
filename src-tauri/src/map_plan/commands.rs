//! The Tauri commands of the plan proposals (`MPR-map-plan-proposals.md`,
//! Contract surface). Each command body is a function of this module that a
//! test calls on a mock application.

use super::edits::RowEdits;
use super::errors::error;
use super::model::{MapPlanError, MapPlanProposal, MapPlanRow, RowFields, RowState};
use super::recording::open_store;
use super::{deciding, rules, store};
use crate::conversation::decisions::counted;
use crate::conversation::{
    record_author_decision, Decided, DecisionContext, DecisionKind, DecisionSubject, Place,
    SubjectKind,
};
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

/// CTL-FR-JIAA `plan`: the entry of the author's decision about one row. A Go
/// accepts the rows of its package through `deciding`, and it has one entry of its
/// own (CTL-FR-YXNG). An accept that GitHub refused leaves the row failed, so
/// nothing is decided yet, and the retry that succeeds writes the entry.
pub(crate) fn record_row_decision<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal: &MapPlanProposal,
    row_key: &str,
    decided_at: Option<DecisionContext>,
) {
    let Some(row) = proposal.rows.iter().find(|row| row.key == row_key) else { return };
    let words = match row.state {
        RowState::Accepted => format!("You accepted {} into the plan", row.title()),
        RowState::Rejected => format!("You did not take {} into the plan", row.title()),
        RowState::Waiting | RowState::Failed => return,
    };
    let result = row.result.as_ref();
    let milestone = result.and_then(|r| r.milestone_number.as_ref()).map(ToString::to_string);
    let kind = if milestone.is_some() { SubjectKind::Milestone } else { SubjectKind::Item };
    let made = result.and_then(|r| {
        r.issue_number.as_ref().map(ToString::to_string).or_else(|| r.task_id.clone())
    });
    let subject =
        DecisionSubject { kind, reference: milestone.or(made), name: row.title().to_string() };
    let decided = Decided::new(DecisionKind::Plan, subject, words, decided_at)
        .refused_if(row.state == RowState::Rejected)
        .asked_in(&proposal.discussion_id, &proposal.comment_id);
    record_author_decision(app, decided);
}

/// CTL-FR-YXNG: the one entry of an act that rejected the rows `keys`. A new
/// feature or task names it before a new milestone does.
pub(crate) fn record_rows_rejected<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal: &MapPlanProposal,
    keys: &[String],
    place: Place,
) {
    let rows = || {
        let rejected = |row: &&MapPlanRow| row.state == RowState::Rejected;
        proposal.rows.iter().filter(rejected).filter(|row| keys.contains(&row.key))
    };
    let is_milestone = |row: &&MapPlanRow| matches!(row.fields, RowFields::CreateMilestone(_));
    let Some(first) = rows().min_by_key(is_milestone) else { return };
    let more = match rows().count() - 1 {
        0 => String::new(),
        n => format!(", with {}", counted(n, "more part")),
    };
    let name = first.title().to_string();
    let words = format!("You did not take {name} into the plan{more}");
    let subject = DecisionSubject { kind: SubjectKind::Item, reference: None, name };
    let decided = Decided::new(DecisionKind::Plan, subject, words, place)
        .refused_if(true)
        .asked_in(&proposal.discussion_id, &proposal.comment_id);
    record_author_decision(app, decided);
}

/// `"reject map plan rows (discussion id, proposal id, row keys)"` (MPR-FR-TZNY).
#[project_scope_macros::project_scoped]
#[tauri::command]
pub async fn reject_map_plan_rows(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
    row_keys: Vec<String>,
    decided_at: Option<DecisionContext>,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || {
        let (proposal, rejected) =
            deciding::reject_rows(&app, &discussion_id, &proposal_id, &row_keys)?;
        record_rows_rejected(&app, &proposal, &rejected, decided_at.into());
        Ok(proposal)
    })
    .await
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
    decided_at: Option<DecisionContext>,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || {
        let of = (discussion_id.as_str(), proposal_id.as_str());
        let accepted = deciding::accept_row_with_edits(&app, of.0, of.1, &row_key, edits.as_ref())?;
        record_row_decision(&app, &accepted, &row_key, decided_at);
        Ok(accepted)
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
    decided_at: Option<DecisionContext>,
) -> Result<MapPlanProposal, MapPlanError> {
    run_off_thread(move || {
        let rejected = deciding::reject_row(&app, &discussion_id, &proposal_id, &row_key)?;
        record_row_decision(&app, &rejected, &row_key, decided_at);
        Ok(rejected)
    })
    .await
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
    run_off_thread(move || {
        let retried = deciding::retry_row(&app, &discussion_id, &proposal_id, &row_key)?;
        record_row_decision(&app, &retried, &row_key, None);
        Ok(retried)
    })
    .await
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

/// MPR-FR-IZKL, `"hold map plan follow up (proposal id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn hold_map_plan_follow_up(
    app: crate::runtime::AppHandle,
    proposal_id: String,
) -> Result<(), MapPlanError> {
    open_store(&app)?;
    super::follow_up::hold(&proposal_id);
    Ok(())
}

/// MPR-FR-IZKL, `"release map plan follow up (discussion id, proposal id)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn release_map_plan_follow_up(
    app: crate::runtime::AppHandle,
    discussion_id: String,
    proposal_id: String,
) -> Result<(), MapPlanError> {
    super::follow_up::release(&app, &discussion_id, &proposal_id);
    Ok(())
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
