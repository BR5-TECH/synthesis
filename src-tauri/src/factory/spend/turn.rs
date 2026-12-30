//! GXD-FR-FIUG, GXD-FR-GXIA, SPL-FR-VTQE: the spend of each agent turn of a
//! run of a Factory item. The graduation dispatch seam calls [`record_turn`]
//! when a turn ends, also when the turn was cancelled, timed out, or failed:
//! what the backend reported before it stopped is recorded.
//!
//! The record is appended on the calling thread, before the caller writes the
//! run and emits its change, so the cost gate (SPL-FR-VSIM) sees the record
//! before any start that the run change causes. The append is one line.

use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::store::{home, load, StateFile};
use crate::graduation::GraduationRun;
use crate::implementation_agents::{TurnFailure, TurnReport, TurnUsage};
use crate::logging::{log_warn, Domain, BUFFER};

use super::model::{scopes_of, SpendRecord, TurnKind};

/// SPL-FR-VTQE: the kind of a turn, from the part of the loop it ran.
pub fn turn_kind(run: &GraduationRun, part: &str) -> TurnKind {
    match part {
        "review" => TurnKind::Review,
        "proof" => TurnKind::Proof,
        "semantic_merge" => TurnKind::Merge,
        // SPL-FR-CGTX.
        _ if run.is_drift() => TurnKind::DriftCheck,
        _ if run.is_merge() => TurnKind::Merge,
        _ => TurnKind::Work,
    }
}

/// GXD-FR-FIUG, GXD-FR-GXIA: what the backend reported for the turn. A turn
/// that ran reports what its agent reported, and zero where it reported
/// nothing. A turn that never ran reports nothing.
pub fn usage_of(outcome: &Result<TurnReport, TurnFailure>) -> Option<TurnUsage> {
    outcome.as_ref().ok().map(|report| report.usage.unwrap_or_default())
}

/// FOR-FR-BIPY, FOR-FR-VCOV: the item a run belongs to: the task record
/// that lists it as a run or a merge run, or the record whose task branch it
/// stands on, or the record of the run it was restarted from. A run whose
/// record the start has not written yet is found by its task branch.
pub fn item_of_run(state: &StateFile, run: &GraduationRun) -> Option<String> {
    if let Some(item) = state.item_of_run(&run.id) {
        return Some(item.to_string());
    }
    state
        .tasks
        .iter()
        .find(|t| {
            let on_branch =
                !run.stream_id.is_empty() && t.stream_id.as_deref() == Some(&run.stream_id);
            let restarted =
                run.restarted_from_run_id.as_ref().is_some_and(|from| t.runs.contains(from));
            on_branch || restarted
        })
        .map(|t| t.item_id.clone())
}

/// GXD-FR-FIUG, SPL-FR-VTQE, SPL-FR-KZPE: the record of one turn of the item,
/// with the milestone and the release of the item. `None` where the turn
/// never ran.
pub fn spend_record_of(
    item_id: &str,
    run: &GraduationRun,
    part: &str,
    outcome: &Result<TurnReport, TurnFailure>,
    scopes: (Option<String>, Option<String>),
) -> Option<SpendRecord> {
    let usage = usage_of(outcome)?;
    Some(SpendRecord {
        at: crate::notes::now_rfc3339(),
        turn: turn_kind(run, part),
        run_id: Some(run.id.clone()),
        item_id: Some(item_id.to_string()),
        conversation_id: None,
        milestone: scopes.0,
        release: scopes.1,
        input: usage.input,
        output: usage.output,
        money: usage.money,
    })
}

fn warn<R: Runtime>(app: &AppHandle<R>, code: &str) {
    log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "factory spend of a turn not recorded",
        crate::log_fields! { "code" => code },
    );
}

/// GXD-FR-FIUG: record the spend of one turn of `run`, where the run belongs
/// to a task record of the Factory. Any other run records nothing. The record
/// is written before this returns (SPL-FR-VSIM).
pub fn record_turn<R: Runtime>(
    app: &AppHandle<R>,
    run: &GraduationRun,
    part: &str,
    outcome: &Result<TurnReport, TurnFailure>,
) {
    // SPL-FR-CGTX: a drift run belongs to no item, so its spend counts in the
    // project scope alone.
    if run.is_drift() {
        if let Some(usage) = usage_of(outcome) {
            record_drift_turn(app, run, part, usage);
        }
        return;
    }
    let state = match home(app).and_then(|h| load(&h)) {
        Ok(state) => state,
        Err(e) => return warn(app, &e.code),
    };
    let Some(item_id) = item_of_run(&state, run) else { return };
    // A turn that never ran makes no record, so the plan is not read for it.
    if usage_of(outcome).is_none() {
        return;
    }
    // SPL-FR-KZPE: the milestone and the release of the item as the plan
    // stands now. A plan that cannot be read records the item alone.
    let scopes = match crate::factory::orchestrator::plan::read_plan(app) {
        Ok(plan) => scopes_of(&plan.document, &item_id),
        Err(e) => {
            warn(app, &e.code);
            (None, None)
        }
    };
    let Some(record) = spend_record_of(&item_id, run, part, outcome, scopes) else { return };
    // `record_spend` logs its own refusal.
    let _ = super::ops::record_spend(app, &BUFFER, record);
}

/// SPL-FR-CGTX: the spend of one turn of a drift run.
fn record_drift_turn<R: Runtime>(
    app: &AppHandle<R>,
    run: &GraduationRun,
    part: &str,
    usage: TurnUsage,
) {
    let record = SpendRecord {
        at: crate::notes::now_rfc3339(),
        turn: turn_kind(run, part),
        run_id: Some(run.id.clone()),
        item_id: None,
        conversation_id: None,
        milestone: None,
        release: None,
        input: usage.input,
        output: usage.output,
        money: usage.money,
    };
    let _ = super::ops::record_spend(app, &BUFFER, record);
}

/// SPL-FR-QAOP: record the spend of one turn of a Factory discussion. It
/// names no item and counts in the project scope alone.
pub fn record_discussion_turn<R: Runtime>(
    app: &AppHandle<R>,
    conversation_id: &str,
    input: u64,
    output: u64,
    money: Option<f64>,
) {
    let record = SpendRecord {
        at: crate::notes::now_rfc3339(),
        turn: TurnKind::Discussion,
        run_id: None,
        item_id: None,
        conversation_id: Some(conversation_id.to_string()),
        milestone: None,
        release: None,
        input,
        output,
        money,
    };
    let _ = super::ops::record_spend(app, &BUFFER, record);
}
