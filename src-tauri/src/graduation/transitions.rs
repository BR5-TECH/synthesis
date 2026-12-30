//! The one funnel a run's state changes through (GRD-FR-QJHM).

use super::*;
use crate::project_scope::ProjectStores;

/// Move a run to `next`, durably, and tell every reader.
///
/// Every state change goes through here, so the stage, the stream hold, the
/// task lock and the events are settled in one place rather than at each call
/// site.
pub fn transition<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    next: GraduationRunState,
) -> Result<(), String> {
    // A run that has ended has ended: nothing moves it again. The **store** is
    // what answers that, not the copy in hand: a turn is driven from a thread of
    // its own, so a run the author discarded while it ran is terminal on disk
    // and still `working` here (GRD-FR-EWTN). A `failed` run alone moves once
    // more, to `discarded`, because the author discards it (GRD-FR-RKWQ).
    let reopens = reopens(run, next);
    if has_ended(run.state, next) && !reopens {
        return Ok(());
    }
    let stored = runs::load_run(app, &run.id).ok();
    if stored.as_ref().is_some_and(|stored| has_ended(stored.state, next) && !reopens) {
        return Ok(());
    }
    // AWK-FR-SAKY, GRD-FR-HRXA: a loop whose attempt ended holds a copy that
    // does not read `waiting`, and writes nothing over the run that waits.
    if stored.as_ref().is_some_and(|stored| stored.state == GraduationRunState::Waiting)
        && run.state != GraduationRunState::Waiting
        && next != GraduationRunState::Waiting
    {
        return Ok(());
    }
    // GRD-FR-KSMB: agent work is entered from the queue or from agent work
    // alone. A loop that a command stopped holds a copy that still reads
    // `working`, and it must not bring back a run the command rested.
    if let Some(stored) =
        stored.as_ref().filter(|stored| agent_work_refused(app, stored.state, next, &run.id))
    {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation refused to move a run at rest into agent work",
            log_fields! {
                "run_id" => run.id.clone(),
                "stored_state" => stored.state.as_str().to_string(),
                "next" => next.as_str().to_string(),
            },
        );
        return Err(format!("{ERR_RUN_STATE_NOT_PERMITTED}: {}", stored.state.as_str()));
    }
    // RPR-FR-KWCA, RPR-FR-SOHA: a run whose work is done waits for its pull
    // request, and the end that makes it starts from here.
    let waits = waits_for_pull_request(app, run, next);
    let next = if waits { GraduationRunState::Waiting } else { next };
    let was = run.state;
    let held_queue = run.holds_queue();
    let paused = matches!(
        run.interruption.as_ref().map(|i| i.reason),
        Some(GraduationInterruptionReason::AuthorPause)
    );

    run.state = next;
    // GRD-FR-BNTC: the run was dispatched, so it holds its queue from here until
    // it is completed or discarded, also while it waits in `queued` again.
    if next.holds_queue() {
        run.dispatched = true;
    }
    // GOB-FR-HXUZ: the stage and the condition are persisted in the same
    // durable write as the change that set them.
    run.observability.apply_state(next, paused);

    // GRD-FR-BNTC: a run that has stopped holding its queue releases it, and
    // the stream's record is cleared with it (WKS-FR-JQJA). A run that rests
    // keeps both: only the end of a run frees a queue, and a `failed` run frees
    // it for a merge run, a PR summary run, and a drift run alone (GRD-FR-PUFC,
    // GRD-FR-DWAQ). The release
    // comes after the save below, so a save that fails leaves the stream held
    // as the stored run still holds it.
    let releases = held_queue && !run.holds_queue();
    if !releases && !next.is_agent_work() {
        // The loop that drove the run is ending. Its claim is not the hold, which
        // the stored run carries (GRD-FR-BSWV), so a Continue that follows finds
        // no stale claim in its way.
        if let Some(state) = app.try_project_store::<GraduationState>() {
            state.release_run(&run.queue_key(), &run.id);
        }
    }
    // GRD-FR-GMTX: a run reaching a terminal state reclaims nothing of the
    // stream. No branch is deleted, no working copy removed, no commit undone.

    runs::save_run_logged(app, run, "transition")?;
    if releases {
        release_stream(app, run);
    }
    // GRD-FR-LCWE: the exchange branch belongs to the run, so a run that
    // completes or is discarded has it deleted. A `failed` run keeps it until
    // the author discards the run.
    if next.work_is_done() || next == GraduationRunState::Discarded {
        super::exchange_cleanup::delete_run_exchange_branch(app, run);
    }
    events::announce_queue(app, run);
    // GRD-FR-UESX: a run that ended and holds its queue no more can leave the
    // queue idle, and an idle queue's sandbox VM stops (EAC-FR-LQRI).
    if (next.is_terminal() && !run.holds_queue()) || next == GraduationRunState::Waiting {
        idle_sandbox::stop_sandbox_if_idle(app, run);
    }
    // GRD-FR-ZHNV: the run is reported while it executes and in no other state.
    run_progress::sync(app, run);

    // DRS-FR-KQTW: the task's status follows the runs, so a run that ends
    // releases the lock it held. A merge run holds no task.
    if (next.is_terminal() || next == GraduationRunState::Waiting) && !run.input.task_id.is_empty()
    {
        crate::tasks::announce(app, crate::tasks::TaskChange::to(&run.input.task_id, Vec::new()));
    }
    // WKS-FR-WULF: a stream's row names its merge run and that run's state, so a
    // change of the run is a change of the listing.
    if run.is_merge() {
        crate::streams::announce_changed(app, &run.project_key);
        // GRD-FR-KZPT: a merge run that ended and is not driven by this process
        // has what it owns removed now. A driven one is removed by its own loop.
        if next.is_terminal() {
            crate::graduation::reclaim_ended_merge_run(app, run);
        }
    }
    // GRD-FR-TYVT: a PR summary run that ended and is not driven by this
    // process has its disposable checkout removed now.
    if run.is_pr_summary() && next.is_terminal() {
        crate::graduation::reclaim_ended_pr_summary_run(app, run);
    }
    // DRF-FR-VBVF, GRD-FR-PFSB: the check of a drift run follows the run, and an
    // ended one that no loop drives has its checkout removed now.
    if let Some(data) = run.drift.as_ref() {
        crate::factory::drift::run_side::on_run_changed(app, &data.check_id, next);
        crate::graduation::reclaim_ended_drift_run(app, run);
    }
    // OCR-FR-FJFI, OCR-FR-AWDH: a rework run that ended and is not driven by
    // this process has what it owns removed now.
    if run.is_change_rework() && next.is_terminal() {
        crate::graduation::reclaim_ended_rework_run(app, run);
    }
    // RPR-FR-SOHA: a run whose work is done starts the pull request end. It is
    // the last step, so the end reads the record this change wrote. A run that
    // completes with a pull request had its end already.
    let completes = next == GraduationRunState::Completed && was != GraduationRunState::Waiting;
    if waits || (completes && run.pull_request.is_none()) {
        super::pull_request_end::start_after_completion(app, run);
    }
    Ok(())
}

/// RPR-FR-KWCA: a `completed` run that records an `open` pull request waits
/// again.
fn reopens(run: &GraduationRun, next: GraduationRunState) -> bool {
    run.state == GraduationRunState::Completed
        && next == GraduationRunState::Waiting
        && run.pull_request.as_ref().is_some_and(|held| held.state == PullRequestState::Open)
}

/// GRD-FR-WTGN: whether the move to `next` ends the work of a run that ends in
/// a pull request, so the run waits for it rather than completes.
///
/// A run that waits already, and a run whose pull request is merged or closed,
/// completes.
fn waits_for_pull_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    next: GraduationRunState,
) -> bool {
    next == GraduationRunState::Completed
        && !run.state.work_is_done()
        && run.pull_request.as_ref().is_none_or(|held| held.state == PullRequestState::Open)
        && super::pull_request_end::can_make(app, run)
}

/// Whether a run in `state` can no longer move to `next`.
///
/// `completed` and `discarded` end a run for good. `failed` ends it too, except
/// that the author's discard of it is accepted (GRD-FR-RKWQ).
fn has_ended(state: GraduationRunState, next: GraduationRunState) -> bool {
    match state {
        GraduationRunState::Completed | GraduationRunState::Discarded => true,
        GraduationRunState::Failed => next != GraduationRunState::Discarded,
        _ => false,
    }
}

/// GRD-FR-KSMB: whether a run stored in `state` may move to `next`, where
/// `next` is agent work. A move that is not into agent work is not checked here.
///
/// A run moves into `working` or `reviewing` from `queued`, `working` or
/// `reviewing`, and into `proving` from `reviewing` or `queued` alone.
pub(super) fn enters_agent_work_from(state: GraduationRunState, next: GraduationRunState) -> bool {
    use GraduationRunState as S;
    match next {
        S::Proving => matches!(state, S::Queued | S::Reviewing | S::Proving),
        _ if next.is_agent_work() => matches!(state, S::Queued | S::Working | S::Reviewing),
        _ => true,
    }
}

/// GRD-FR-KSMB / GRL-FR-WCZE: whether a write that puts the run stored in
/// `stored` into `next` is refused.
///
/// A run at rest or ended is never put into agent work. A `queued` run is not
/// put into agent work by a loop that a command stopped: that loop's copy can
/// still read `working` after the author continued the run. Such a loop also
/// writes no `queued` over a run that waits or ended (AWK-FR-SAKY).
pub(super) fn agent_work_refused<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stored: GraduationRunState,
    next: GraduationRunState,
    run_id: &str,
) -> bool {
    if !enters_agent_work_from(stored, next) {
        return true;
    }
    let stale_queued = next == GraduationRunState::Queued
        && matches!(stored, GraduationRunState::Waiting | GraduationRunState::Completed);
    (stale_queued || (next.is_agent_work() && stored == GraduationRunState::Queued))
        && app
            .try_project_store::<GraduationState>()
            .is_some_and(|state| state.loop_stopped(run_id))
}

/// GOB-FR-VVNI: move the run to a stage and record why.
pub fn enter_stage<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    stage: observability::GraduationVisualStage,
    reason: observability::StageReason,
) -> Result<(), String> {
    let pass = run.pass();
    run.observability.note_stage(stage, pass, crate::notes::now_rfc3339(), reason);
    // Most callers go on after a failed save, so it is logged here.
    runs::save_run_logged(app, run, "enter_stage")
}

/// GRD-FR-BNTC / WKS-FR-JQJA: release the stream this run was holding, in
/// memory and on the stream's own record.
pub(super) fn release_stream<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) {
    if let Some(state) = app.try_project_store::<GraduationState>() {
        state.release_run(&run.queue_key(), &run.id);
    }
    // An ordinary worktree has no stream record to clear (GRD-FR-ZVNO).
    let released = if run.stream_id.is_empty() {
        Ok(())
    } else {
        crate::streams::release_stream(app, &run.stream_id, &run.id)
    };
    if let Err(reason) = released {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "graduation could not clear a stream's busy mark",
            log_fields! {
                "run_id" => run.id.clone(),
                "stream_id" => run.stream_id.clone(),
                "reason" => reason,
            },
        );
    }
}

/// Rest a run on a stop it may be continued from (GRD-FR-XVUD).
pub fn interrupt<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: GraduationInterruptionReason,
    detail: impl Into<String>,
) -> Result<(), String> {
    // GRD-FR-BNTC: `interrupted` holds the queue and the project slot, whatever
    // stopped the run, so no interruption gives either back. GRD-FR-DWAQ: a drift run
    // gives both back.
    run.interruption = Some(GraduationInterruption {
        reason,
        at: crate::notes::now_rfc3339(),
        detail: detail.into(),
        resume_requested_at: None,
    });
    transition(app, run, GraduationRunState::Interrupted)
}

/// Rest a run on a condition the author clears (GRD-FR-QJHM).
///
/// GRL-FR-QZFB: the same condition twice in a row is not a condition Continue
/// clears. The first one rests the run `blocked`, so the author clears it
/// against the work standing in the working copy. A second one carrying the
/// same code rests the run `awaiting_author` instead, and the author decides
/// rather than continuing into it again. Both states hold the queue and the
/// project slot (GRD-FR-BNTC).
///
/// `resume_part` is recorded either way, so whichever state the run rests in it
/// resumes at the phase it stopped in (GXD-FR-TJRV).
pub fn block<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    code: impl Into<String>,
    message: impl Into<String>,
    clears_by: impl Into<String>,
    resume_part: &str,
) -> Result<(), String> {
    block_with(app, run, code, message, clears_by, resume_part, BlockerOpenSpec::default())
}

/// GRD-FR-UJII, OFP-FR-TBHX: what an OpenSpec blocker holds beside its code.
#[derive(Clone, Debug, Default)]
pub struct BlockerOpenSpec {
    pub cause: Option<String>,
    pub detail: Option<String>,
    pub diagnostics: Vec<crate::openspec::CliDiagnostic>,
}

/// The same, with the cause, the detail, and the diagnostics of an OpenSpec
/// failure on the blocker.
pub fn block_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    code: impl Into<String>,
    message: impl Into<String>,
    clears_by: impl Into<String>,
    resume_part: &str,
    openspec: BlockerOpenSpec,
) -> Result<(), String> {
    let code = code.into();
    let attempt = if run.checkpoint.blocked_code.as_deref() == Some(code.as_str()) {
        run.checkpoint.block_attempts.saturating_add(1)
    } else {
        1
    };
    run.checkpoint.blocked_code = Some(code.clone());
    run.checkpoint.block_attempts = attempt;
    run.checkpoint.resume_part = Some(resume_part.to_string());
    run.blocker = Some(GraduationBlocker {
        code,
        message: message.into(),
        clears_by: clears_by.into(),
        attempt,
        cause: openspec.cause,
        detail: openspec.detail,
        diagnostics: openspec.diagnostics,
    });
    // GRD-FR-WKMD: the run keeps its blocker in either state. What tells the
    // two apart is the state, not the absence of the record.
    let next = if attempt >= driver::BLOCK_ATTEMPT_BOUND {
        GraduationRunState::AwaitingAuthor
    } else {
        GraduationRunState::Blocked
    };
    transition(app, run, next)
}

/// GRL-FR-QZFB: a phase that got past what blocked it starts the count again.
///
/// Without this a run that blocked once, was continued, and then worked for an
/// hour before blocking on the same code much later would read as two
/// consecutive blocks and rest for the author over nothing.
pub fn clear_block_count(run: &mut GraduationRun) {
    run.checkpoint.blocked_code = None;
    run.checkpoint.block_attempts = 0;
}
