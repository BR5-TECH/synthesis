//! Graduation (`GRD-graduation.md`).
//!
//! The backend module that turns a finished task prompt into committed work. A
//! task is refined in conversation until its author judges the prompt ready;
//! **graduation** is what happens next — the prompt is captured, an execution
//! agent is driven against a work stream's working copy until it reports the
//! work finished, a fresh agent session reviews what it wrote, and the
//! application commits the result onto the stream's branch.
//!
//! The application enforces no shape on the work itself: what a change must
//! contain is what the project's own instructions and skills say, read by the
//! agent in the repository it stands in (GRL-FR-DAIB).
//!
//! ## Why a durable queued run rather than a modal
//!
//! Authoring the next prompt, reading an already-committed change, and starting
//! another run all continue while one is working (GRD-FR-QJHM). That is only
//! true if the work outlives the surface that started it, so everything about a
//! run is on disk before it is useful (GSU-FR-RJRF) and a relaunch finds an
//! interrupted run to continue rather than nothing at all.
//!
//! ## What this module does not do
//!
//! It says nothing to a model and takes no round — that is
//! `graduation::driver` (`../ai/GRL-graduation-loop.md`). It launches no
//! container — that is `crate::tools::agent_exec`
//! (`../tools/EAC-execute-agent-cli.md`), which this module supplies no vendor,
//! model, effort, credential, or container argument to (GXD-FR-KXXB). It owns
//! no branch and no working copy — those are `crate::streams`'
//! (`WKS-work-streams.md`) — and it merges nothing into a base branch: the work of
//! a stream reaches its target branch through a pull request
//! (`RPR-run-pull-request.md`).

use crate::project_scope::ProjectStores;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::fs::{self as fsa};
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};

pub mod driver;
pub mod logs;
pub mod observability;
pub mod statistics;

mod answers;
mod archive_candidates;
mod arrangement;
pub(crate) mod assist;
mod branch_names;
pub(crate) mod branch_update;
mod cascade;
pub mod change_runs;
mod commands;
mod commit;
mod continue_rest;
mod decided_commands;
mod direct;
mod drift_run;
mod errors;
mod events;
mod exchange_cleanup;
pub mod executors;
mod findings;
mod idle_sandbox;
mod landings;
pub mod live_escalation;
pub mod live_turn;
mod log_commands;
mod merge_run;
pub mod openspec_start;
mod permissions;
pub mod plan_updates;
mod pr_summary;
pub mod proof;
mod pull_request_desk;
mod pull_request_end;
mod queue;
mod read_failure;
mod record;
pub(crate) mod remote_run;
mod run_activity;
mod run_creation;
mod run_notes;
mod run_notes_commands;
mod run_progress;
mod runs;
mod scheduler;
mod send_back;
mod standing;
mod start_preflight;
mod state;
mod steering;
mod store;
mod transitions;
mod turn_restart;
mod write_check;

pub use archive_candidates::{stream_archive_candidates, ArchiveCandidate};
pub use arrangement::*;
pub use assist::*;
pub use branch_names::on_branches_renamed;
pub use change_runs::*;
pub use commands::*;
pub use commit::*;
pub use decided_commands::*;
pub use direct::*;
pub use drift_run::*;
pub use errors::*;
pub use events::{
    GRADUATION_LOG_RECORDS_APPENDED, GRADUATION_QUEUE_CHANGED, GRADUATION_RUN_CHANGED,
};
pub use executors::*;
pub use findings::*;
pub use landings::*;
pub use live_turn::{LiveTurn, PendingPermission, SteeringEntry};
pub use log_commands::*;
pub use logs::{GraduationLogIndexes, GraduationLogStream};
pub use merge_run::{
    enqueue_merge_run, pull_title, reclaim_ended_merge_run, update_title, GraduationMergeData,
    GraduationMergeResult, MergePublished, MergeRestart, MergeRunRequest, PullMergeSubject,
    PullSource, MERGE_PASS_BUDGET,
};
pub(crate) use merge_run::{log_merge_boundary, MergeBoundary};
pub use observability::{
    GraduationObservability, GraduationStageCondition, GraduationVisualStage, PassRecord,
    PassStatus, StageReason, StageTransition,
};
pub use permissions::*;
pub use pr_summary::*;
pub use pull_request_end::*;
pub use queue::{
    agent_work_run_on_stream, holder_of_queue, latest_run_for, live_run_on_worktree, load_queue,
    next_eligible, position_in_queue, project_queue, queue_of, queued_counts_by_stream,
    require_no_running_graduation, require_unlocked_task, slot_holders, streams_with_runs,
    task_graduation, task_graduation_stands,
};
pub use record::*;
pub use run_activity::{run_activity, RunActivity};
#[cfg(test)]
pub(crate) use run_activity::{ActivityRow, LastStep};
pub(crate) use run_notes::revise_follow_up;
pub use run_notes::{
    record_agent_note, record_follow_up, FollowUpInput, ERR_FOLLOW_UP_DECIDED, ERR_RUN_NOT_FOUND,
    ERR_UNKNOWN_FOLLOW_UP,
};
pub use run_notes_commands::*;
#[cfg(test)]
pub(crate) use run_notes_commands::{decide_follow_up_with, record_task};
pub use run_progress::{end_with_loop as end_run_progress, PROGRESS_KIND_GRADUATION};
pub(crate) use runs::load_run_if_present;
pub use runs::{
    load_run, record_checkpoint, record_escalation, save_run, save_run_logged,
    validate_escalation_request,
};
pub use scheduler::*;
pub use send_back::*;
pub use state::GraduationState;
pub(crate) use steering::undeliver_queued;
pub use steering::*;
pub use store::{
    is_checkout_name, new_checkout_nonce, new_run_id, read_queue_index, read_run_record,
    store_base, store_fs, try_read_queue_index, write_queue_index, QueueIndex, QueueIndexEntry,
    StoreBase,
};
pub(crate) use store::{DRIFT_DIR, PR_SUMMARY_DIR, REVIEW_DIR};
pub use turn_restart::restart_live_turn;
pub(crate) use turn_restart::waits_for_nobody;
/// The sync of a run's progress operation, for a test that holds a stale copy.
#[cfg(test)]
pub(crate) fn run_progress_sync_for_test<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) {
    run_progress::sync(app, run);
}
pub use transitions::{block, enter_stage, interrupt, transition};
// ---------------------------------------------------------------------------
// Lifecycle (GRD-FR-TWMA)
// ---------------------------------------------------------------------------

/// GRD-FR-TWMA: a project change and an application shutdown stop every running
/// turn.
///
/// **A change of active worktree stops nothing**: a run works in its stream's
/// working copy, which the author's active worktree is not.
pub fn interrupt_running<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    reason: GraduationInterruptionReason,
) {
    let Some(state) = app.try_project_store::<GraduationState>() else {
        return;
    };
    let Some(queue) = project_queue(app) else {
        state.cancel_all(reason);
        return;
    };
    // REX-FR-QUIT: this stop leaves each remote session as it is.
    for run in &queue.runs {
        crate::tools::agent_exec::remote::detach_run(&run.id);
    }
    state.cancel_all(reason);
    for run in queue.runs {
        // GRD-FR-TWMA: a stop reaches a running turn. A `blocked` run holds its
        // stream but runs no turn, so it rests as it stands (GRD-FR-XVUD).
        if !run.state.is_agent_work() {
            continue;
        }
        let Ok(mut run) = load_run(app, &run.id) else {
            continue;
        };
        // GXD-FR-TJRV: a run stopped in the review resumes at the review.
        // POD-FR-HERX: a run stopped in `proving` resumes at the proof step.
        if let Some(part) = driver::phases::resume_part_of(run.state) {
            run.checkpoint.resume_part = Some(part.to_string());
        }
        // Nothing the turn wrote is undone: what it left in the stream is
        // committed as an abandoned turn when the run is next continued
        // (GRD-FR-SWOJ).
        let _ = transitions::interrupt(app, &mut run, reason, "The application stopped the run.");
    }
}

/// GRD-FR-EGWS / WKS-FR-RQVM: a stream a merge or an update held is free again,
/// so the earliest eligible run waiting on it starts.
///
/// A run whose claim that reconciliation refused stays queued, and nothing but
/// this call dispatches it once the stream is free.
pub fn advance_stream_queue<R: tauri::Runtime>(app: &tauri::AppHandle<R>, stream_id: &str) {
    logging::log_debug(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation offered a freed stream's queue a dispatch",
        log_fields! { "stream_id" => stream_id.to_string() },
    );
    scheduler::dispatch_pending(app);
}

/// GRD-FR-XVUD: on the first read of a project's queue after launch, a run the
/// store holds as working with no loop behind it is marked abandoned.
///
/// The stream it held is released with it, so a stream nothing will ever release
/// is not left busy for good (WKS-FR-LWEI).
pub fn sweep_abandoned_runs<R: tauri::Runtime>(app: &tauri::AppHandle<R>, queue: &GraduationQueue) {
    let Some(state) = app.try_project_store::<GraduationState>() else {
        return;
    };
    reclaim_ended_runs(app, queue);
    sweep_abandoned_only(app, &state, queue);
}

/// What ended runs own, and review checkouts nothing finished, are reclaimed on
/// every read of the queue.
pub fn reclaim_ended_runs<R: tauri::Runtime>(app: &tauri::AppHandle<R>, queue: &GraduationQueue) {
    // GRL-FR-YKRI: a review checkout the application never finished is reclaimed
    // here too, for the same reason and at the same moment.
    driver::review_checkout::sweep_stranded(app, queue);
    // GRD-FR-PFMD: a merge run that ended has what it owns removed. A removal
    // that fails is logged and does not stop the read.
    for run in &queue.runs {
        if run.is_merge() && run.state.is_terminal() && driver::merge_workspace::stands(app, run) {
            reclaim_ended_merge_run(app, run);
        }
        // GRD-FR-TYVT: the disposable checkout of an ended PR summary run goes
        // on the same terms.
        reclaim_ended_pr_summary_run(app, run);
        // GRD-FR-PFSB: and the checkout of an ended drift run.
        reclaim_ended_drift_run(app, run);
        // OCR-FR-FJFI: and what an ended rework run owns.
        reclaim_ended_rework_run(app, run);
    }
    release_streams_of_failed_merges(app, queue);
}

/// GRD-FR-XAUK: a `failed` merge run holds no stream (GRD-FR-PUFC), so a stream
/// whose record still names one is released.
fn release_streams_of_failed_merges<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    queue: &GraduationQueue,
) {
    let failed = queue
        .runs
        .iter()
        .filter(|run| run.is_merge() && run.state == GraduationRunState::Failed)
        .map(|run| run.id.as_str())
        .collect();
    let released = crate::streams::release_streams_of(app, &failed);
    if released == 0 {
        return;
    }
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation released streams that failed merge runs still held",
        log_fields! { "streams" => released as i64 },
    );
    crate::streams::announce_changed(app, &queue.project_key);
    scheduler::dispatch_pending(app);
}

/// GRD-FR-XVUD: the runs no loop stands behind are moved to `interrupted`.
fn sweep_abandoned_only<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &GraduationState,
    queue: &GraduationQueue,
) {
    for summary in &queue.runs {
        // GRD-FR-XVUD: `working` and `reviewing` alone. A `blocked` run also
        // holds its stream, but it is resting on a condition the author clears
        // rather than on a loop that has gone, so a relaunch leaves it blocked.
        // GRD-FR-XVUD / GRD-FR-QWLP: a run that a loop of this process is
        // still inside is not abandoned, also where a command released its claim.
        if !summary.state.is_agent_work()
            || state.is_driving(&summary.id)
            || state.is_looping(&summary.id)
        {
            continue;
        }
        // RBU-FR-BVKT: no discard writes while the launch undoes an update.
        let _write = state.write_guard();
        let Ok(mut run) = load_run(app, &summary.id) else {
            continue;
        };
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation found a run the application had stopped without stopping",
            log_fields! {
                "run_id" => run.id.clone(),
                "stream_id" => run.stream_id.clone(),
            },
        );
        // GRS-FR-IOHF: the record was saved at the last turn boundary, and the
        // files hold what the stopped turn wrote after it.
        logs::reconcile_saved(app, &mut run);
        // RBU-FR-CZWN: a write of a branch update that did not end is undone.
        branch_update::recover_run(app, &mut run);
        // GXD-FR-ELUF: a run abandoned in the review resumes at the review.
        // GRD-FR-XVUD: a run abandoned in `proving` resumes at the proof step.
        if let Some(part) = driver::phases::resume_part_of(run.state) {
            run.checkpoint.resume_part = Some(part.to_string());
        }
        let _ = transitions::interrupt(
            app,
            &mut run,
            GraduationInterruptionReason::ExecutionAbandoned,
            "The application stopped while this run was working.",
        );
    }
}

// The module's own tests. Declared last so the production half of this file
// is the whole of it, which is what the filesystem-access guard sweeps.
#[cfg(test)]
mod tests;
