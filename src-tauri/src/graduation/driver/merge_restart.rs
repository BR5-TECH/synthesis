//! The restart of a merge run on the current tips (`GRD-graduation.md`
//! GRD-FR-XHSE, GRD-FR-KCZW, GRD-FR-PZPW, GRD-FR-VVFL, GRD-FR-HYUN).
//!
//! A tip that moved does not end the run. The merge is built again, the work of
//! the run is carried to it, and the run continues with a work turn. The record
//! names the carried tree before the merge worktree changes: an old worktree
//! that is measured against a new snapshot reads as a change that reverts the
//! commits the branch got.

use std::path::Path;

use super::merge_drive::{derived_tree, end_failed};
use super::turns::note_blocked;
use super::*;
use crate::graduation::logs::{self, GraduationLogProducer, StructuredEvent};
use crate::graduation::{
    log_merge_boundary, GraduationMergeResult, MergeBoundary, MergePublished, MergeRestart,
};
use crate::logging::LogLevel;
use crate::streams::{
    CarriedMerge, MergeRestartFailure, MergeRestarted, ERR_MERGE_BRANCH_MOVED,
    ERR_UNSUPPORTED_CONFLICT,
};

/// GRD-FR-LXXH: the restart could not be made, and Continue tries again.
pub(crate) const ERR_MERGE_RESTART_FAILED: &str = "merge_restart_failed";

/// What the check of the pinned tips came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tips {
    /// Both tips stand, or the run is no merge run.
    Stand,
    /// A tip moved and the merge restarted. The next turn is a work turn.
    Restarted,
    /// The run came to rest or ended, and the cause is recorded.
    Stopped,
}

/// Where the run stood when its tips were checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Work,
    /// The review, or the apply that follows it.
    Review,
}

/// GRD-FR-XHSE: the check of the pinned tips, and the restart where one moved.
pub(crate) fn check_tips<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    phase: Phase,
) -> Tips {
    let Some(data) = run.merge.as_ref() else {
        return Tips::Stand;
    };
    let moved = crate::streams::merge_tips_moved(app, data);
    note(
        app,
        run,
        LogLevel::Info,
        "graduation checked the pinned tips of a merge run",
        "tip_check",
        if moved { ERR_MERGE_BRANCH_MOVED } else { "ok" },
        crate::logging::Fields::new(),
    );
    if moved {
        restart(app, run, worktree, phase)
    } else {
        Tips::Stand
    }
}

/// GRD-FR-KCZW: restart the merge of a run whose tip moved.
pub(super) fn restart<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    phase: Phase,
) -> Tips {
    let Some(data) = run.merge.clone() else {
        return Tips::Stand;
    };
    let restarted = derived_tree(worktree, &data.snapshot_commit)
        .map_err(MergeRestartFailure::Failed)
        .and_then(|settled| crate::streams::restart_merge(app, &run.id, &data, settled));
    let carried = match restarted {
        Ok(MergeRestarted::Carried(carried)) => *carried,
        Ok(MergeRestarted::AlreadyMerged) => return complete_already_merged(app, run),
        Err(failure) => return stop(app, run, phase, failure),
    };

    // The restart takes as long as Git takes, and a pause or a discard that came
    // in that time stands.
    if commanded_meanwhile(app, run) {
        return Tips::Stopped;
    }
    let before = run.clone();
    let redo = carried.redo_paths.len();
    adopt(app, run, carried, phase);
    // GRD-FR-PZPW: one durable write, before the worktree changes. A write that
    // fails leaves the run on its old pins, which the worktree still matches.
    if let Err(reason) = crate::graduation::save_run_logged(app, run, "merge_restart::restart") {
        *run = before;
        return stop(app, run, phase, MergeRestartFailure::Failed(reason));
    }
    if let Err(reason) = place_carried(app, run, worktree) {
        return stop(app, run, Phase::Work, MergeRestartFailure::Failed(reason));
    }
    note(
        app,
        run,
        LogLevel::Info,
        "graduation restarted a merge run on the current tips",
        "restart",
        "restarted",
        log_fields! { "redo_paths" => redo as i64 },
    );
    if run.observability.current_stage == observability::GraduationVisualStage::Review {
        let _ = transitions::enter_stage(
            app,
            run,
            observability::GraduationVisualStage::Working,
            observability::StageReason::MergeRestarted,
        );
    }
    let event = StructuredEvent::new(GraduationLogProducer::StageTransition, "merge restarted")
        .with("pass", run.pass())
        .with("redo_paths", redo as u64);
    if logs::emit(app, run, event) {
        Tips::Restarted
    } else {
        Tips::Stopped
    }
}

/// GRD-FR-KCZW, GRD-FR-VVFL, GRD-FR-HYUN, GRD-FR-SQXC: what the record of the
/// run holds after a restart.
fn adopt<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    carried: CarriedMerge,
    phase: Phase,
) {
    let stands_at = run.pass();
    let judged = run
        .observability
        .passes
        .last()
        .is_some_and(|record| record.pass == stands_at && record.verdict.is_some());
    let pass = if judged { stands_at + 1 } else { stands_at };

    if let Some(merge) = run.merge.as_mut() {
        let mut redo_paths = carried.redo_paths;
        // GRD-FR-SQXC: no review judged the paths of the restart before this
        // one, so they are still to be done again.
        if let Some(earlier) = merge.restarts.last().filter(|earlier| earlier.pass == pass) {
            redo_paths.extend(earlier.redo_paths.iter().cloned());
            redo_paths.sort();
            redo_paths.dedup();
        }
        merge.restarts.push(MergeRestart {
            at: crate::notes::now_rfc3339(),
            pass,
            previous_base_tip: std::mem::replace(&mut merge.base_tip, carried.base_tip.clone()),
            previous_stream_tip: std::mem::replace(
                &mut merge.stream_tip,
                carried.stream_tip.clone(),
            ),
            base_tip: carried.base_tip,
            stream_tip: carried.stream_tip,
            redo_paths,
        });
        merge.merge_base = carried.merge_base;
        merge.snapshot_commit = carried.snapshot_commit.clone();
        merge.carried_commit = Some(carried.carried_commit);
        merge.changed_paths = carried.changed_paths;
        merge.unresolved_paths = carried.unresolved_paths;
        merge.conflicts = carried.conflicts;
    }
    run.base_commit = Some(carried.snapshot_commit);

    let limit = settings::LoopSettings::read(app).pass_limit_from(run, pass);
    let nothing_open = run.checkpoint.open_findings().is_empty();
    let checkpoint = &mut run.checkpoint;
    checkpoint.pass = pass;
    checkpoint.pass_floor = pass;
    checkpoint.pass_limit = limit;
    if nothing_open {
        checkpoint.loop_instruction = None;
    }
    // A review turn's answers stand in the decision ledger, which the work turn
    // carries. The session that asked judged a tree that is gone.
    if phase == Phase::Review {
        checkpoint.pending_escalation_answers.clear();
        checkpoint.resume = None;
    }
    checkpoint.resume_part = None;
    checkpoint.check_gate = None;
    checkpoint.continue_check_correction = None;
    checkpoint.answer_correction = None;
    checkpoint.verdict_refusals = 0;
    run.blocker = None;
    transitions::clear_block_count(run);
}

/// GRD-FR-PZPW: write the carried tree of the last restart into the merge
/// worktree, where the record says that the worktree does not hold it yet.
pub(super) fn place_carried<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> Result<(), String> {
    let Some(data) = run.merge.as_ref() else {
        return Ok(());
    };
    let Some(carried) = data.carried_commit.clone() else {
        return Ok(());
    };
    let changed = merge_workspace::write_carried(worktree, &data.snapshot_commit, &carried)?;
    run.checkpoint.changed_paths = changed;
    if let Some(merge) = run.merge.as_mut() {
        merge.carried_commit = None;
    }
    // A record that still names the tree would write it again over later work.
    crate::graduation::save_run_logged(app, run, "merge_restart::place_carried").inspect_err(|_| {
        if let Some(merge) = run.merge.as_mut() {
            merge.carried_commit = Some(carried);
        }
    })
}

/// GRD-FR-MDQZ, GRD-FR-EWTN: whether a command moved the run while this loop held
/// its copy. The store answers, and what the command wrote is left as it is.
fn commanded_meanwhile<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> bool {
    let Ok(stored) = crate::graduation::load_run(app, &run.id) else {
        return false;
    };
    if stored.state == run.state {
        return false;
    }
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Backend],
        "graduation left the restart of a merge run: a command moved the run",
        log_fields! {
            "run_id" => run.id.clone(),
            "stored_state" => stored.state.as_str().to_string(),
        },
    );
    true
}

/// GRD-FR-YQXE: the base branch holds the stream, so the run is complete.
fn complete_already_merged<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Tips {
    if commanded_meanwhile(app, run) {
        return Tips::Stopped;
    }
    if let Some(merge) = run.merge.as_mut() {
        merge.result = Some(GraduationMergeResult {
            published: MergePublished::AlreadyMerged,
            commit: None,
            merged_paths: Vec::new(),
        });
    }
    run.checkpoint.resume_part = None;
    run.blocker = None;
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Done,
        observability::StageReason::Finished,
    );
    let _ = transitions::transition(app, run, GraduationRunState::Completed);
    note(
        app,
        run,
        LogLevel::Info,
        "graduation completed a merge run: the base branch already holds the stream",
        "restart",
        "already_merged",
        crate::logging::Fields::new(),
    );
    Tips::Stopped
}

/// GRD-FR-LXXH: end or rest a run whose merge cannot restart.
pub(super) fn stop<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    phase: Phase,
    failure: MergeRestartFailure,
) -> Tips {
    // A save that the store refused because of a command ends here too.
    if commanded_meanwhile(app, run) {
        return Tips::Stopped;
    }
    let (level, outcome, reason) = match failure {
        MergeRestartFailure::BranchUnreadable => {
            (LogLevel::Warn, ERR_MERGE_BRANCH_MOVED, String::new())
        }
        MergeRestartFailure::UnsupportedConflict => {
            (LogLevel::Warn, ERR_UNSUPPORTED_CONFLICT, String::new())
        }
        MergeRestartFailure::Failed(reason) => (LogLevel::Error, ERR_MERGE_RESTART_FAILED, reason),
    };
    note(
        app,
        run,
        level,
        "graduation could not restart a merge run on the current tips",
        "restart",
        outcome,
        log_fields! { "reason" => reason.clone() },
    );
    match outcome {
        ERR_MERGE_BRANCH_MOVED => {
            end_failed(
                app,
                run,
                outcome,
                "A branch of this merge can no longer be read. Nothing was written.",
            );
        }
        ERR_UNSUPPORTED_CONFLICT => {
            end_failed(
                app,
                run,
                outcome,
                "A branch moved, and the new conflict must be settled with Git. Nothing was written.",
            );
        }
        _ => {
            note_blocked(app, run, outcome);
            // The tips can come back to the pins, and the run then resumes at
            // the phase it stood in.
            let part = match phase {
                Phase::Work => phases::PART_WORK,
                Phase::Review => phases::PART_REVIEW,
            };
            let _ = transitions::block(
                app,
                run,
                outcome,
                reason,
                "Continue the run to restart the merge on the current branches.",
                part,
            );
        }
    }
    Tips::Stopped
}

fn note<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    level: LogLevel,
    message: &str,
    boundary: &str,
    outcome: &str,
    extra: crate::logging::Fields,
) {
    log_merge_boundary(
        app,
        run,
        MergeBoundary {
            level,
            domains: &[Domain::Ai, Domain::Backend],
            message,
            boundary,
            outcome,
            pass: Some(run.pass()),
            paths: None,
            extra,
        },
    );
}
