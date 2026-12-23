//! MPR-FR-GVOD to MPR-FR-YQBK: the rows that rework the unpublished change
//! requests of a feature, and the order of the change requests of a proposal.
//! No row of this file makes a request to GitHub.

use super::applying::{failed, Applied};
use super::errors::{ERR_CHANGED_ON_TRACKER, ERR_CHANGE_UNAVAILABLE};
use super::model::{
    DropDraftFields, MapPlanProposal, MapPlanRow, ModifyDraftFields, OrderRef, RowConflict,
    RowError, RowFields, RowResult, RowState,
};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::ops_publish::set_change_request_order;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::fs::RootFs;
use crate::git::write_guard::off_main::in_sequence;
use crate::logging::BUFFER;
use crate::project::ProjectState;

fn unavailable() -> Applied {
    failed(ERR_CHANGE_UNAVAILABLE, "The change is no change request without a task any more.")
}

/// MPR-FR-INZT: whether the draft is an unpublished change request with no task
/// and no issue of a failed create, and no run holds it.
fn is_open<R: tauri::Runtime>(app: &tauri::AppHandle<R>, draft_id: &str) -> bool {
    let recorded = Snapshot::take(app, &LiveEffects).is_ok_and(|s| {
        s.unpublished()
            .iter()
            .any(|u| u.draft_id == draft_id && u.item_id.is_none() && u.issue.is_none())
    });
    recorded && crate::graduation::require_unlocked_draft(app, draft_id).is_ok()
}

/// MPR-FR-NVRH: the field changed since the agent read the change.
fn edited(field: &str) -> Applied {
    let conflict = RowConflict { field: field.to_string(), current: None };
    Applied::Failed(
        RowError {
            code: ERR_CHANGED_ON_TRACKER.to_string(),
            message: "The change was edited after the proposal was made.".to_string(),
            conflict: Some(Box::new(conflict)),
            ..RowError::default()
        },
        None,
    )
}

/// MPR-FR-NVRH: the new prompt and the new name of a change request. Each value
/// must still be the one of the proposal, or the new one already.
pub(super) fn modify_draft<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    store: &RootFs,
    proposal: &MapPlanProposal,
    fields: &ModifyDraftFields,
) -> Applied {
    let id = fields.draft_id.as_str();
    let Ok(root) = project.require_root() else { return unavailable() };
    let _sequence = in_sequence();
    if !is_open(app, id) {
        return unavailable();
    }
    let Ok(now) = crate::drafts::read_draft_prompt(&root, id) else { return unavailable() };
    let change = |field: &str| fields.changes.iter().find(|c| c.field == field);
    let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
    for (field, current) in [("body", &now.content), ("name", &now.draft.name)] {
        let Some(change) = change(field) else { continue };
        let known = [text(&change.before), text(&change.after)];
        if !known.iter().flatten().any(|v| same_text(v, current)) {
            return edited(field);
        }
    }
    let write_failed = || failed("write_failed", "The change could not be written.");
    if let Some(body) = change("body").and_then(|c| text(&c.after)) {
        let Ok(agent) = super::reprepare::proposing_agent(store, proposal) else {
            return write_failed();
        };
        let written = crate::draft_history::record_accepted_text(
            app,
            &root,
            store,
            id,
            &body,
            (&proposal.id, &agent),
        );
        if written.is_err() {
            return write_failed();
        }
    }
    if let Some(name) = change("name").and_then(|c| text(&c.after)) {
        if name != now.draft.name {
            let Ok(record) = crate::drafts::rename_draft_impl(&root, id, &name) else {
                return write_failed();
            };
            let paths = record.prompt_path.into_iter().collect();
            crate::drafts::announce(app, crate::drafts::DraftChange::to(id, paths));
            crate::synthesis_store::state::share_draft(app, id);
        }
    }
    Applied::Done(Box::new(RowResult {
        draft_id: Some(id.to_string()),
        applied_changes: Some(fields.changes.iter().map(|c| c.field.clone()).collect()),
        ..RowResult::default()
    }))
}

/// The line endings of the project can differ from those of the agent.
fn same_text(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n") == b.replace("\r\n", "\n")
}

/// MPR-FR-FTNW: archive the draft. The author can restore it.
pub(super) fn drop_draft<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    fields: &DropDraftFields,
) -> Applied {
    let id = fields.draft_id.as_str();
    let Ok(root) = project.require_root() else { return unavailable() };
    let _sequence = in_sequence();
    if !is_open(app, id) {
        return unavailable();
    }
    let archived = crate::drafts::DraftStatus::Archived;
    if crate::drafts::set_draft_status_impl(&root, id, archived).is_err() {
        return failed("write_failed", "The change could not be archived.");
    }
    crate::drafts::announce(app, crate::drafts::DraftChange::record_of(id));
    crate::synthesis_store::state::share_draft(app, id);
    Applied::Done(Box::new(RowResult { draft_id: Some(id.to_string()), ..RowResult::default() }))
}

/// The order that a row sets, or `None` where it sets none.
fn order_of(row: &MapPlanRow) -> Option<Vec<OrderRef>> {
    match &row.fields {
        RowFields::NewDraft(fields) => (!fields.after.is_empty()).then(|| fields.after.clone()),
        RowFields::ModifyDraft(fields) => {
            let change = fields.changes.iter().find(|c| c.field == "after")?;
            serde_json::from_value(change.after.clone()).ok()
        }
        _ => None,
    }
}

/// MPR-FR-YQBK: the orders that the accept of the row at `at` completes: its
/// own, and the one of each accepted row that names it. A named row that is not
/// accepted gives no order. Pure.
fn completed_orders(rows: &[MapPlanRow], at: usize) -> Vec<(String, Vec<String>)> {
    let accepted = |r: &MapPlanRow| r.state == RowState::Accepted;
    let draft_of = |r: &MapPlanRow| r.result.as_ref().and_then(|x| x.draft_id.clone());
    let key = rows[at].key.as_str();
    rows.iter()
        .enumerate()
        .filter(|(_, r)| accepted(r))
        .filter_map(|(i, r)| {
            let order = order_of(r)?;
            let named = order.iter().any(|o| matches!(o, OrderRef::Row { row } if row == key));
            if i != at && !named {
                return None;
            }
            let ids = order
                .iter()
                .filter_map(|o| match o {
                    OrderRef::Row { row } => {
                        rows.iter().find(|r| r.key == *row && accepted(r)).and_then(draft_of)
                    }
                    OrderRef::Draft { draft, .. } => Some(draft.clone()),
                    OrderRef::Item { item, .. } => Some(item.clone()),
                })
                .collect();
            Some((draft_of(r)?, ids))
        })
        .collect()
}

/// MPR-FR-YQBK: store the orders that the accept of the row at `at` completes.
/// A failure keeps the accept, and the Factory logs it.
pub(super) fn store_orders<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal: &MapPlanProposal,
    at: usize,
) {
    for (draft_id, after) in completed_orders(&proposal.rows, at) {
        let _ = set_change_request_order(app, &BUFFER, &LiveEffects, &draft_id, after);
    }
}
