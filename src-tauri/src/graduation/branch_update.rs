//! A branch update that a work turn asks for (`RBU-run-branch-update.md`).
//!
//! The agent asks with `request_branch_update`
//! (`RBT-request-branch-update-tool.md`). The application performs the update
//! after the turn: it fetches the target branch of the run and merges it into
//! the working copy of the run, without a commit. The merged target commits
//! become parents of the next commit of the run.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::*;
use crate::implementation_agents::{ProcessOutcome, TurnFailure, TurnReport};

mod apply;
mod fetch;
pub(crate) mod handover;
mod merge;
pub(crate) mod parents;
mod perform;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use perform::probe;
pub(crate) use perform::{perform, recover_run, Performed};

/// RBU-FR-UAVE: how many updates in a row can change nothing.
const IDLE_LIMIT: u32 = 3;

/// RBT-FR-HZAM: the fixed refusal past the idle limit.
pub(crate) const IDLE_REFUSAL: &str = "Synthesis updated this branch three times in a row and nothing changed. It will not do it again before a work turn of this run is accepted. Continue your work with the files you have.";

/// RBT-FR-HZAM: the fixed refusal for a request that cannot be kept.
pub(crate) const NOT_KEPT_REFUSAL: &str = "Synthesis could not keep the request. Nothing changed. Continue your work with the files you have, or call the tool again.";

/// The requests this process holds, by run. The loop holds its own copy of a
/// run while a turn works, so the desk cannot write there.
static HELD: LazyLock<Mutex<HashMap<String, BranchUpdateRequest>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn held() -> std::sync::MutexGuard<'static, HashMap<String, BranchUpdateRequest>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// RBU-FR-DQMK: a task run and an OpenSpec apply run on a work stream.
pub(crate) fn run_can_update(run: &GraduationRun) -> bool {
    !run.stream_id.is_empty()
        && !run.is_direct()
        && !run.is_merge()
        && !run.is_pr_summary()
        && !run.is_drift()
        && !run.is_change_rework()
}

/// RBU-FR-ZKPA: the branch an update of `run` takes its code from. An
/// assisted work attempt takes the present base of the pull request.
pub(crate) fn source_branch(run: &GraduationRun) -> Option<String> {
    let present = run
        .attempt()
        .and(run.assist.as_ref())
        .and_then(|assist| assist.read.as_ref())
        .map(|read| &read.target_branch)
        .filter(|branch| !branch.is_empty());
    present.or(run.target_branch.as_ref()).cloned()
}

/// Give `run` the request this process holds for it.
pub(super) fn overlay(run: &mut GraduationRun) {
    if let Some(request) = held().get(&run.id) {
        run.checkpoint.branch_update.requested = Some(request.clone());
    }
}

/// RBU-FR-LVSE: record one pending update, durably. `Ok` holds the source
/// branch, `Err` the refusal that the agent reads.
pub(crate) fn request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<String, String> {
    let run = runs::load_run(app, run_id).map_err(|_| {
        log(app, run_id, "graduation could not keep a branch update request", "not_read");
        NOT_KEPT_REFUSAL.to_string()
    })?;
    let source = source_branch(&run).unwrap_or_default();
    if run.checkpoint.branch_update.requested.is_some() {
        return Ok(source);
    }
    if run.checkpoint.branch_update.idle_updates >= IDLE_LIMIT {
        log(app, run_id, "graduation refused a branch update request", "idle_limit");
        return Err(IDLE_REFUSAL.to_string());
    }
    let request =
        BranchUpdateRequest { requested_at: crate::notes::now_rfc3339(), pass: run.pass() };
    held().insert(run_id.to_string(), request);
    if runs::save_live_fields(app, run_id, "request_branch_update").is_err() {
        held().remove(run_id);
        log(app, run_id, "graduation could not keep a branch update request", "not_kept");
        return Err(NOT_KEPT_REFUSAL.to_string());
    }
    log(app, run_id, "graduation recorded a branch update request", "requested");
    Ok(source)
}

/// The request of `run` is answered or dropped: forget the held one. The
/// caller saves the run.
pub(crate) fn take(run: &mut GraduationRun) {
    held().remove(&run.id);
    run.checkpoint.branch_update.requested = None;
}

/// RBU-FR-NBXR: the work turn asked for an update, so nothing of its answer is
/// read. An answer that was refused reads as a turn that completed.
pub(crate) fn without_answer(
    run: &GraduationRun,
    outcome: Result<TurnReport, TurnFailure>,
) -> Result<TurnReport, TurnFailure> {
    if run.checkpoint.branch_update.requested.is_none() {
        return outcome;
    }
    outcome.map(|mut execution| {
        if execution.process_outcome == ProcessOutcome::InvalidStructuredOutput {
            execution.process_outcome = ProcessOutcome::Completed;
            execution.refusal = None;
            execution.response = None;
        }
        execution
    })
}

/// RBU-FR-WNDI: the working copy of `run` starts again from the head of its
/// stream, so nothing of an earlier update stands: no request, no parent, and
/// no write that did not end.
pub(crate) fn reset(run: &mut GraduationRun) {
    take(run);
    run.checkpoint.branch_update = BranchUpdateState::default();
}

/// RBU-FR-QDLB: one record of an update step. No path and no content.
pub(crate) fn log<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    message: &str,
    outcome: &str,
) {
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        message,
        log_fields! { "run_id" => run_id, "outcome" => outcome },
    );
}

/// RBU-FR-PYHM: the updates of a run, as a turn input carries them.
pub(crate) fn turn_input(run: &GraduationRun) -> Vec<serde_json::Value> {
    run.branch_updates
        .iter()
        .map(|update| {
            let mut entry = serde_json::json!({
                "source_branch": update.source_branch,
                "result": update.result.as_str(),
                "conflicting_paths": update.conflicting_paths,
                "updated_paths": update.updated_paths,
            });
            if let Some(commit) = &update.target_commit {
                entry["target_commit"] = commit.clone().into();
            }
            if let Some(failure) = &update.failure {
                entry["failure"] = failure.clone().into();
            }
            entry
        })
        .collect()
}
