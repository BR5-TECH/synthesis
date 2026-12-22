//! The answer of a completed work turn that rested the run on its container
//! (`../core/GRD-graduation.md` GRD-FR-HWKB, GRD-FR-VTQS).
//!
//! The container can still write in the working copy, so the run rests. The
//! answer itself is complete: it can hold a long turn's work and questions for
//! the author, so it waits on the checkpoint and Continue settles it.

use super::check_tree;
use super::corrections::Corrected;
use super::drive::settings_for_dispatch;
use super::stops::Stop;
use super::turns::*;
use super::*;
use crate::graduation::{GraduationEscalationRoute, KeptAnswer};
use std::path::Path;

/// GRD-FR-HWKB: what is kept of `outcome`, or `None` where the turn runs
/// again after Continue. A review is not kept: a container that still runs can
/// change the work after the review read it.
pub(super) fn of_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    worktree: &Path,
    outcome: &Result<AgentExecution, AgentExecutionError>,
    origin: GraduationEscalationOrigin,
) -> Option<KeptAnswer> {
    let execution = outcome.as_ref().ok()?;
    if origin != GraduationEscalationOrigin::Work
        || execution.process_outcome != ProcessOutcome::Completed
    {
        return None;
    }
    let tree = check_tree::left_by_turn(worktree, run)
        .inspect_err(|reason| {
            logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[Domain::Backend],
                "graduation could not read the tree a kept answer left",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason.clone() },
            );
        })
        .ok();
    Some(KeptAnswer {
        response: execution.response.clone(),
        session: execution.session.clone(),
        tree,
        escalation: run
            .escalation
            .clone()
            .filter(|escalation| escalation.route == GraduationEscalationRoute::Tool),
        late_answers: Vec::new(),
    })
}

/// GRD-FR-HWKB: put `answer` on the stored record `fresh`, which the caller
/// saves. `run` is the loop's own copy.
pub(super) fn keep<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    fresh: &mut GraduationRun,
    mut answer: KeptAnswer,
) {
    answer.late_answers = crate::graduation::live_escalation::take_late_answers(&run.id);
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation kept the answer of a turn whose container may still run",
        log_fields! {
            "run_id" => run.id.clone(),
            "escalation" => answer.escalates(),
            "late_answers" => answer.late_answers.len() as i64,
            "tree_kept" => answer.tree.is_some(),
        },
    );
    // The kept answer holds the open question, so Continue drops none
    // (GRD-FR-ZJHD).
    if answer.escalation.is_some() {
        fresh.escalation = None;
    }
    // GRL-FR-HWLD: the turn that gave this answer spent its correction.
    fresh.checkpoint.answer_correction.clone_from(&run.checkpoint.answer_correction);
    fresh.checkpoint.kept_answer = Some(answer);
}

/// GRD-FR-VTQS: the kept answer in place of a dispatched turn, with the tree
/// kept beside it. `None` where the run rests instead.
///
/// The checks before a dispatch apply, the total time excepted: no turn runs,
/// so none is refused for its time.
pub(super) fn settle_first<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    cancellation: &CancellationToken,
) -> Option<(Corrected, Option<String>)> {
    // GRL-FR-WCZE: a cancelled loop moves its run into no agent-work state.
    if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
        abandon(app, run, worktree, Stop::of_reason(reason));
        return None;
    }
    // GRD-FR-XHSE: a merge run whose tips moved settles nothing.
    if merge_drive::moved(app, run) {
        return None;
    }
    let settings = settings_for_dispatch(app, run, phases::PART_WORK);
    // GRL-FR-XBUE: a budget the author lowered rests the run here too.
    if run.pass_beyond_window() {
        rest_for_author(app, run);
        return None;
    }
    if !super::work_turn::enter_working(app, run) {
        return None;
    }
    let kept = run.checkpoint.kept_answer.take()?;
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation settles a kept answer in place of a turn",
        log_fields! { "run_id" => run.id.clone(), "pass" => run.pass() as i64 },
    );
    if kept.escalation.is_some() {
        run.escalation = kept.escalation;
    }
    crate::graduation::live_escalation::keep_late_answers(&run.id, kept.late_answers);
    let execution = AgentExecution {
        process_outcome: ProcessOutcome::Completed,
        exit_code: Some(0),
        response: kept.response,
        stdout: Default::default(),
        stderr: Default::default(),
        duration_ms: 0,
        resume_unavailable: false,
        session: kept.session,
        refusal: None,
        vendor_failure: None,
        // The author continued the run, which says that the container is gone.
        container_removed: true,
    };
    let bound = settings.turn_bound(run.turn_time_used_ms);
    Some((Corrected::Settle(Box::new(Ok(execution)), bound), kept.tree))
}

/// GRD-FR-VTQS: put `kept` back where a stop came between the move into
/// `working` and the settlement. The stop settled nothing, so Continue settles
/// the answer. A command that moved the run on wrote the stored record, which
/// still holds it.
pub(super) fn put_back_after_stop<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    kept: Option<KeptAnswer>,
) {
    if !put_back(run, kept) {
        return;
    }
    logging::log_info(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation keeps an answer that a stop did not let it settle",
        log_fields! { "run_id" => run.id.clone() },
    );
    let _ = crate::graduation::save_run_logged(app, run, "kept_answer::put_back_after_stop");
}

fn put_back(run: &mut GraduationRun, kept: Option<KeptAnswer>) -> bool {
    if kept.is_none() || run.state != GraduationRunState::Interrupted {
        return false;
    }
    run.checkpoint.kept_answer = kept;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // GRD-FR-VTQS: a stop beside the settlement loses no answer, and an answer
    // that was settled does not come back.
    #[test]
    fn only_a_stop_puts_a_kept_answer_back() {
        for (state, back) in [
            (GraduationRunState::Interrupted, true),
            (GraduationRunState::AwaitingAuthor, false),
            (GraduationRunState::Queued, false),
            (GraduationRunState::Working, false),
        ] {
            let mut run = GraduationRun::new_for_test("g1", "d1", "2026-12-22T09:00:00Z");
            run.state = state;
            assert_eq!(put_back(&mut run, Some(KeptAnswer::default())), back, "{state:?}");
            assert_eq!(run.checkpoint.kept_answer.is_some(), back, "{state:?}");
            assert!(!put_back(&mut run, None), "a turn that settled no kept answer");
        }
    }
}
