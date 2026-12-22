//! The parts of the loop that belong to a merge run alone
//! (`GRD-graduation.md` GRD-FR-XHSE, GRD-FR-AQNW, GRD-FR-JSBE).
//!
//! A merge run drives the same loop as every run: a work turn, a review turn and
//! a bounded number of passes. What differs is where it stands and what a `ready`
//! review leads to. It stands in a worktree of its own, seeded from the merge
//! snapshot, and a `ready` review leads to the **apply** of the merge onto the
//! base branch, which is guarded by the pinned tips and by the repository update
//! guard. This module holds those differences so `drive.rs` reads as the loop.

use std::path::PathBuf;

use super::drive::Step;
use super::merge_restart::{self, Phase, Tips};
use super::turns::note_blocked;
use super::*;
use crate::graduation::logs::{self, GraduationLogProducer, StructuredEvent};
use crate::graduation::{
    commit, log_merge_boundary, GraduationFailure, GraduationMergeResult, MergeBoundary,
    MergePublished, ReviewFinding,
};
use crate::logging::LogLevel;
use crate::streams::{MergeApplyFailure, StreamMergePublication};

/// GRD-FR-PRBZ: a pull run's rebase could not reproduce the settled tree.
pub(crate) const ERR_PULL_REBASE_UNSETTLED: &str = "pull_rebase_unsettled";
/// GRD-FR-PAPX: a pull run's worktree no longer holds its branch.
pub(crate) const ERR_PULL_TARGET_CHANGED: &str = "pull_target_changed";

/// End a merge run `failed` with a typed failure that is not retried.
pub(super) fn end_failed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    code: &str,
    message: &str,
) {
    run.failure = Some(GraduationFailure {
        code: code.to_string(),
        message: message.to_string(),
        retryable: false,
    });
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Done,
        observability::StageReason::Ended,
    );
    let _ = transitions::transition(app, run, GraduationRunState::Failed);
}

/// GRD-FR-KZPT: what a merge run needs before its first turn of a dispatch: its
/// worktree, its base commit, and a merge of the tips its branches stand at.
///
/// `None` where the run came to rest instead, having recorded why.
pub(super) fn prepare<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Option<PathBuf> {
    // GRD-FR-AQNW: a merge that reached the base branch and was recorded as
    // applied is a completed run, whatever stopped the loop before the state
    // moved. Applying it again would find its own result in the base worktree.
    if run.merge.as_ref().is_some_and(|data| data.result.is_some()) {
        // GRD-FR-UXXF: a loop that stopped between the apply and the landings
        // records them now. A run that has its landing keeps it.
        record_merge_landings(app, run);
        let _ = transitions::enter_stage(
            app,
            run,
            observability::GraduationVisualStage::Done,
            observability::StageReason::Finished,
        );
        let _ = transitions::transition(app, run, GraduationRunState::Completed);
        return None;
    }
    let worktree = match merge_workspace::ensure(app, run) {
        Ok(path) => path,
        Err(reason) => {
            // GXD-FR-TJRV: the phase the run stopped in stays the phase it
            // resumes at.
            let resume_part =
                run.checkpoint.resume_part.clone().unwrap_or_else(|| phases::PART_WORK.to_string());
            log_merge_boundary(
                app,
                run,
                MergeBoundary {
                    level: LogLevel::Error,
                    domains: &[Domain::Backend],
                    message: "graduation could not prepare a merge worktree",
                    boundary: "dispatch",
                    outcome: "merge_worktree_failed",
                    pass: Some(run.pass()),
                    paths: None,
                    extra: log_fields! { "reason" => reason.clone() },
                },
            );
            note_blocked(app, run, "merge_worktree_failed");
            let _ = transitions::block(
                app,
                run,
                "merge_worktree_failed",
                reason,
                "Continue the run to prepare the merge worktree again.",
                &resume_part,
            );
            return None;
        }
    };
    // GRD-FR-YBUM / GRD-FR-KZPT: every change set of the run is measured from the
    // merge snapshot.
    if run.base_commit.is_none() {
        run.base_commit = run.merge.as_ref().map(|data| data.snapshot_commit.clone());
        let _ = crate::graduation::save_run_logged(app, run, "merge_drive::prepare");
    }
    // The phase the run resumes at, read before a restart clears it.
    let phase = match run.checkpoint.resume_part.as_deref() {
        Some(phases::PART_REVIEW | phases::PART_APPLY) => Phase::Review,
        _ => Phase::Work,
    };
    // GRD-FR-PZPW: a restart that a stop cut in two is finished first.
    if let Err(reason) = merge_restart::place_carried(app, run, &worktree) {
        let failure = crate::streams::MergeRestartFailure::Failed(reason);
        merge_restart::stop(app, run, Phase::Work, failure);
        return None;
    }
    // GRD-FR-VTQS: a kept answer is settled before any dispatch, on the merge
    // that its turn worked on. The dispatch that follows makes the check.
    if run.checkpoint.kept_answer.is_some() {
        return Some(worktree);
    }
    // GRD-FR-XHSE: the check before the dispatch.
    match merge_restart::check_tips(app, run, &worktree, phase) {
        Tips::Stand | Tips::Restarted => Some(worktree),
        Tips::Stopped => None,
    }
}

/// GRD-FR-UXXF: the landings of a stream merge that a merge run applied.
///
/// The commit is the merge commit, or the pinned base tip for an `uncommitted`
/// publication. A pull run is not the merge of a stream, so it records none.
fn record_merge_landings<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) {
    let Some(data) = run.merge.as_ref() else {
        return;
    };
    let Some(result) = data.result.as_ref() else {
        return;
    };
    // GRD-FR-YQXE: a run that wrote nothing landed nothing.
    if data.pull.is_some() || result.published == MergePublished::AlreadyMerged {
        return;
    }
    let commit = result.commit.clone().unwrap_or_else(|| data.base_tip.clone());
    crate::graduation::record_stream_landings(app, &run.stream_id, &data.base_branch, &commit);
}

/// GRD-FR-JSBE: the apply, resumed alone.
///
/// The run stands in the review stage while it applies, so the stage and the
/// state say so before anything is attempted.
pub(super) fn apply_again<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &std::path::Path,
) -> Step {
    match merge_restart::check_tips(app, run, worktree, Phase::Review) {
        Tips::Stand => {}
        // GRD-FR-VVFL: a work turn follows.
        Tips::Restarted => return Step::Continue,
        Tips::Stopped => return Step::Stop,
    }
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Review,
        observability::StageReason::ReviewStarted,
    );
    if transitions::transition(app, run, GraduationRunState::Reviewing).is_err() {
        return Step::Stop;
    }
    run.checkpoint.resume_part = None;
    let _ = crate::graduation::save_run_logged(app, run, "merge_drive::apply_again");
    finish_merge(app, run, worktree)
}

/// GRD-FR-AQNW: a `ready` review leads to the apply of the merge.
///
/// The tree applied is the tree the review stood in: the one derivation of the
/// run's change set over the merge snapshot (GRL-FR-XNQU).
pub(super) fn finish_merge<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &std::path::Path,
) -> Step {
    let Some(data) = run.merge.clone() else {
        return Step::Stop;
    };
    // A discard or a pause that landed between the verdict and the apply stands:
    // the store answers, not the copy in hand.
    if crate::graduation::load_run(app, &run.id).is_ok_and(|stored| {
        stored.state.is_terminal() || stored.state == GraduationRunState::Interrupted
    }) {
        return Step::Stop;
    }
    let tree = match derived_tree(worktree, &data.snapshot_commit) {
        Ok(tree) => tree,
        Err(reason) => return block_apply(app, run, "merge_apply_failed", reason),
    };

    // GRD-FR-PAPX: a pull run lands on its local branch through the safe landing.
    let applied = match data.pull.as_ref() {
        Some(_) => crate::streams::apply_pull_run(app, &data, tree),
        None => crate::streams::apply_merge_run(app, &run.stream_id, &data, tree),
    };
    match applied {
        Ok(applied) => {
            run.merge = run.merge.take().map(|mut merge| {
                let rebased = merge
                    .pull
                    .as_ref()
                    .is_some_and(|pull| pull.strategy == crate::git::PullStrategy::Rebase);
                merge.result = Some(GraduationMergeResult {
                    published: match &merge.publication {
                        _ if rebased => MergePublished::Rebased,
                        StreamMergePublication::Uncommitted => MergePublished::Uncommitted,
                        StreamMergePublication::Commit { .. } => MergePublished::Commit,
                    },
                    commit: applied.commit.clone(),
                    merged_paths: applied.merged_paths.clone(),
                });
                merge
            });
            // A merge commit is recorded in the run's `commits`.
            if let Some(commit) = applied.commit.clone() {
                run.commits.push(commit);
            }
            run.checkpoint.resume_part = None;
            transitions::clear_block_count(run);
            // The result is durable before anything that can fail is attempted:
            // the merge has reached the base branch, and a loop that stopped now
            // completes the run rather than applying the merge a second time.
            let _ = crate::graduation::save_run_logged(app, run, "merge_drive::finish_merge");
            // GRD-FR-UXXF: the stream's completed draft runs land on the base
            // branch in the operation that applied the merge.
            record_merge_landings(app, run);
            let _ = transitions::enter_stage(
                app,
                run,
                observability::GraduationVisualStage::Done,
                observability::StageReason::Finished,
            );
            let _ = transitions::transition(app, run, GraduationRunState::Completed);
            log_merge_boundary(
                app,
                run,
                MergeBoundary {
                    level: LogLevel::Info,
                    domains: &[Domain::Ai, Domain::Backend],
                    message: "graduation applied a merge run",
                    boundary: "apply",
                    outcome: "applied",
                    pass: None,
                    paths: Some(applied.merged_paths.len()),
                    extra: log_fields! { "committed" => applied.commit.is_some() },
                },
            );
            // GRS-FR-WNRC: a record that cannot be written leaves the run as the
            // state machine already has it, which is completed.
            let applied_record =
                StructuredEvent::new(GraduationLogProducer::Commit, "merge_applied")
                    .with("paths", applied.merged_paths.len() as u64)
                    .with("committed", applied.commit.is_some());
            let _ = logs::emit(app, run, applied_record);
            Step::Stop
        }
        // GRD-FR-XHSE: a tip moved between the check and the apply, which wrote
        // nothing.
        Err(MergeApplyFailure::BranchMoved) => {
            match merge_restart::restart(app, run, worktree, Phase::Review) {
                Tips::Stand | Tips::Restarted => Step::Continue,
                Tips::Stopped => Step::Stop,
            }
        }
        // GRL-FR-NDHW: the review let through a result that still holds a marker.
        // The verdict is replaced by one that asks for the paths to be settled,
        // and the loop treats it as any revision of a merge review.
        Err(MergeApplyFailure::MarkersRemaining(paths)) => {
            // GRL-FR-YRJE: the re-check of the review that said `ready` stands.
            let prior_findings = run
                .observability
                .passes
                .last()
                .map(|record| record.prior_findings.clone())
                .unwrap_or_default();
            let mut verdict = ReviewVerdict {
                prior_findings,
                verdict: ReviewOutcome::Revise,
                rationale: "A conflict marker still stands in a path Git could not merge, so the merge was not applied."
                    .to_string(),
                findings: vec![ReviewFinding {
                    id: None,
                    kind: None,
                    severity: ReviewSeverity::Critical,
                    description: format!(
                        "A conflict marker still stands in {}.",
                        paths.join(", ")
                    ),
                    affected_files: paths,
                    correction: "Settle each of these paths so that one version stands and no conflict marker remains."
                        .to_string(),
                }],
            };
            let _ = logs::emit(
                app,
                run,
                StructuredEvent::new(GraduationLogProducer::ReviewTurn, "merge review replaced")
                    .at_level(logs::GraduationLogLevel::Warn)
                    .with("findings", 1u64),
            );
            let pass = run.pass();
            run.checkpoint.record_findings(pass, &mut verdict, false);
            super::drive::revise_or_rest(app, run, &verdict)
        }
        Err(MergeApplyFailure::GuardHeld(reason)) => {
            block_apply(app, run, "merge_guard_held", reason)
        }
        Err(MergeApplyFailure::DirtySide(reason)) => {
            block_apply(app, run, "merge_dirty_side", reason)
        }
        Err(MergeApplyFailure::Failed(reason)) => {
            block_apply(app, run, "merge_apply_failed", reason)
        }
        // GRD-FR-PRBZ: the replay did not reproduce what the run settled.
        Err(MergeApplyFailure::Unsettled(paths)) => {
            block_apply(app, run, ERR_PULL_REBASE_UNSETTLED, paths.join(", "))
        }
        // GRD-FR-PAPX: the worktree no longer holds the branch.
        Err(MergeApplyFailure::TargetChanged) => {
            let message = if is_update(run) {
                "The worktree this update was for no longer holds its branch. Nothing was written. Update again."
            } else {
                "The worktree this pull was for no longer holds its branch. Nothing was written. Pull again."
            };
            end_failed(app, run, ERR_PULL_TARGET_CHANGED, message);
            Step::Stop
        }
    }
}

/// GRU-FR-PLFW: whether the run is a pull run from the default branch, which
/// the author starts again as an update rather than as a pull.
fn is_update(run: &GraduationRun) -> bool {
    run.merge
        .as_ref()
        .and_then(|merge| merge.pull.as_ref())
        .is_some_and(|pull| pull.source == crate::graduation::PullSource::DefaultBranch)
}

/// GRD-FR-JSBE: rest the run `blocked` at the apply. Nothing was written.
fn block_apply<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    code: &str,
    reason: String,
) -> Step {
    note_blocked(app, run, code);
    // GLG-FR-QNLC: an apply that could not proceed is a record of the apply, and
    // one that failed to write is an error. The reason is a typed refusal that
    // can name paths, and never names content.
    log_merge_boundary(
        app,
        run,
        MergeBoundary {
            level: if code == "merge_apply_failed" { LogLevel::Error } else { LogLevel::Warn },
            domains: &[Domain::Ai, Domain::Backend],
            message: "graduation could not apply a merge run",
            boundary: "apply",
            outcome: code,
            pass: None,
            paths: None,
            extra: log_fields! { "reason" => reason.clone() },
        },
    );
    let clears_by = match code {
        "merge_dirty_side" => {
            "Commit or discard the uncommitted work in the named worktree, then continue the merge."
        }
        "merge_guard_held" => {
            "Wait for the update or merge that is running, then continue the merge."
        }
        ERR_PULL_REBASE_UNSETTLED if is_update(run) => {
            "Discard the run, then update again and choose Merge."
        }
        ERR_PULL_REBASE_UNSETTLED => "Discard the run, then pull again and choose Merge.",
        _ => "Resolve what stopped the apply, then continue the merge.",
    };
    let _ = transitions::block(app, run, code, reason, clears_by, phases::PART_APPLY);
    Step::Stop
}

/// The tree the merge worktree settled: the snapshot's tree with the run's
/// change set over it.
pub(super) fn derived_tree(
    worktree: &std::path::Path,
    snapshot_commit: &str,
) -> Result<git2::Oid, String> {
    match commit::run_tree(worktree, snapshot_commit)? {
        Some(derived) => Ok(derived.tree),
        None => {
            let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
            let oid = git2::Oid::from_str(snapshot_commit).map_err(|e| e.to_string())?;
            repo.find_commit(oid).map(|commit| commit.tree_id()).map_err(|e| e.to_string())
        }
    }
}
