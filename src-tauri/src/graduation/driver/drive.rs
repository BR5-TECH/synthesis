//! The one loop: work, then review, at most twice (GRL-FR-VYNX, GRL-FR-ARPX).

use super::corrections::{self, Corrected};
use super::dispatch::TurnRequest;
use super::stops::Stop;
use super::turns::*;
use super::verdicts::*;
use super::*;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::graduation::ReviewFinding;
#[cfg(test)]
use crate::project_scope::ProjectStores;

/// What the loop does after a turn.
pub(super) enum Step {
    /// Go on to the next phase.
    Continue,
    /// The run has come to rest; the loop has already recorded why.
    Stop,
}

/// GRD-FR-EGWS: start a run, on the seams production binds.
///
/// Answers whether the run took its queue and a project slot. A refused claim
/// starts nothing.
pub fn spawn<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, stream_id: &str) -> bool {
    if intercepted(app, run_id, stream_id) {
        return false;
    }
    spawn_with(app, run_id, stream_id, Arc::new(seams::ProjectAgents))
}

/// GTE-FR-YAEB: a build under test that installs the tripwire never reaches the
/// production seam from the queue. The attempt is recorded where the loop would
/// have dispatched, with whether the stream was free for it at that moment, so
/// a scenario that let it happen fails and one that expected it can say the
/// stream was free.
#[cfg(test)]
fn intercepted<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stream_id: &str,
) -> bool {
    let Some(tripwire) = app.try_state::<SpawnTripwire>() else {
        return false;
    };
    if app.try_project_store::<GraduationState>().is_some_and(|state| state.loop_enabled()) {
        let unclaimed = app
            .try_project_store::<GraduationState>()
            .is_some_and(|state| state.holder_of(stream_id).is_none());
        let unmarked = crate::graduation::is_streamless_queue_key(stream_id)
            || crate::streams::stream_of(app, stream_id)
                .is_some_and(|stream| stream.busy_run_id.is_none());
        let unreconciled = app
            .try_project_store::<crate::streams::StreamState>()
            .is_none_or(|state| !(state.has_update_job(stream_id) || state.is_updating(stream_id)));
        tripwire.record(run_id, unclaimed && unmarked && unreconciled);
        // GRD-FR-QWLP: whether a loop still stood in the run or its queue.
        let loop_free = app
            .try_project_store::<GraduationState>()
            .is_some_and(|state| !state.is_looping(run_id) && !state.is_loop_in_queue(stream_id));
        tripwire.record_loop_free(run_id, loop_free);
    }
    true
}

#[cfg(not(test))]
fn intercepted<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _run_id: &str,
    _stream_id: &str,
) -> bool {
    false
}

/// GTE-FR-YAEB: the runs the production queue tried to dispatch in a build
/// under test, each with whether its stream was free at the attempt.
#[cfg(test)]
#[derive(Default)]
pub struct SpawnTripwire {
    attempts: std::sync::Mutex<Vec<(String, bool)>>,
    /// GRD-FR-QWLP: each attempt, with whether no loop stood in the run or its
    /// queue at that moment.
    loop_free: std::sync::Mutex<Vec<(String, bool)>>,
}

#[cfg(test)]
impl SpawnTripwire {
    fn record(&self, run_id: &str, stream_free: bool) {
        let mut attempts = self.attempts.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        attempts.push((run_id.to_string(), stream_free));
    }

    fn record_loop_free(&self, run_id: &str, loop_free: bool) {
        let mut attempts = self.loop_free.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        attempts.push((run_id.to_string(), loop_free));
    }

    /// GRD-FR-QWLP: every attempt with its loop flag so far, and none of them
    /// afterwards.
    pub(crate) fn take_loop_free(&self) -> Vec<(String, bool)> {
        let mut attempts = self.loop_free.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *attempts)
    }

    /// Every attempt recorded so far, and none of them afterwards.
    pub(crate) fn take(&self) -> Vec<(String, bool)> {
        let mut attempts = self.attempts.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *attempts)
    }
}

/// The same, with the dispatch seam supplied.
///
/// A build under test binds a scripted implementation, so what a test drives is
/// the production loop with the execution agent removed rather than a parallel
/// arrangement.
pub fn spawn_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stream_id: &str,
    dispatch: Arc<dyn seams::GraduationDispatch<R>>,
) -> bool {
    let Some(ticket) = super::claim::claim(app, run_id, stream_id) else {
        return false;
    };
    let app = app.clone();
    let run_id = run_id.to_string();
    let stream_id = stream_id.to_string();
    crate::project_scope::context::thread_spawn(move || {
        drive_blocking(&app, &run_id, &stream_id, ticket, dispatch.as_ref());
    });
    true
}

/// Drive one claimed run to rest, on a runtime of this thread's own.
fn drive_blocking<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stream_id: &str,
    ticket: super::claim::LoopTicket,
    dispatch: &dyn seams::GraduationDispatch<R>,
) {
    let super::claim::LoopTicket { cancellation, loop_id } = ticket;
    // GRD-FR-QWLP: the loop ends also where the drive panics, so no loop entry
    // is left to hold the run and its queue for the rest of the process.
    let end = super::claim::LoopEnd { app, run_id, stream_id, loop_id };
    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
        runtime.block_on(async {
            drive(app, run_id, cancellation, dispatch).await;
        });
        release_logs(app, run_id);
    }
    // AWK-FR-SAKY: an attempt that ended while its turn ran is cleaned now.
    crate::graduation::assist::settle_ended(app, run_id);
    // GRD-FR-KZPT: what an ended merge run owns goes once nothing stands in it.
    // The loop is marked finished first, because a run this process still drives
    // is not reclaimed (GRD-FR-PFMD).
    drop(end);
    if let Ok(run) = crate::graduation::load_run(app, run_id) {
        crate::graduation::reclaim_ended_merge_run(app, &run);
        // GRD-FR-TYVT: the same for the checkout of an ended PR summary run.
        crate::graduation::reclaim_ended_pr_summary_run(app, &run);
        // GRD-FR-PFSB: and for the checkout of an ended drift run.
        crate::graduation::reclaim_ended_drift_run(app, &run);
        // OCR-FR-FJFI: the same for the worktree of an ended rework run.
        crate::graduation::reclaim_ended_rework_run(app, &run);
        // OPU-FR-FSCV: and the plan base of an ended apply run.
        crate::graduation::plan_updates::reclaim_plan_base(app, &run);
        // EXP-FR-NEXT: a run that its executor stopped can have another one.
        crate::graduation::executors::settle(app, &run);
    }
    // GRD-FR-QWLP / GRD-FR-TNVD: the slots are offered again only once this
    // loop no longer stands in its run and its queue, so a run continued while
    // this loop stopped is dispatched now. A `failed` run frees its project
    // slot, and a finished run frees its queue too, so the oldest eligible run
    // of the project may start, whichever queue it waits in (GRD-FR-NYSH).
    crate::graduation::advance_all_queues(app);
}

/// Forget the shared log indexes of a run this process has stopped driving.
fn release_logs<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str) {
    logs::release(app, run_id);
}

/// Drive one run to rest on the calling thread, with the dispatch seam supplied.
///
/// This is the whole of what [`spawn_with`] runs, minus the thread. A test that
/// wants the loop wants it to have finished before the assertions read the
/// record, so it takes this route rather than racing a spawned thread.
#[cfg(test)]
pub(crate) fn drive_for_test<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stream_id: &str,
    dispatch: Arc<dyn seams::GraduationDispatch<R>>,
) -> bool {
    let Some(ticket) = super::claim::claim(app, run_id, stream_id) else {
        return false;
    };
    drive_blocking(app, run_id, stream_id, ticket, dispatch.as_ref());
    true
}

/// GRL-FR-VYNX: one pass is a work turn followed by a review turn.
async fn drive<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    cancellation: CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) {
    let Ok(mut run) = crate::graduation::load_run(app, run_id) else {
        return;
    };
    // GRL-FR-UNKD: a PR summary run is one turn, with no pass and no review.
    if run.is_pr_summary() {
        pr_summary_drive::drive(app, &mut run, &cancellation, dispatch).await;
        return;
    }
    // GRL-FR-VCTL: a drift run has a scope turn and then two turns for a part.
    if run.is_drift() {
        drift_drive::drive(app, &mut run, &cancellation, dispatch).await;
        return;
    }
    // GRD-FR-KZPT / GRD-FR-XHSE: a merge run stands in a worktree of its own and
    // is measured from its merge snapshot. It checks its pinned tips before it
    // does anything else, and the stream's working copy is not read at all.
    let merge_worktree = if run.is_merge() {
        match merge_drive::prepare(app, &mut run) {
            Some(path) => Some(path),
            None => return,
        }
    } else if run.is_change_rework() {
        // OCR-FR-QUSP: a rework run stands in a worktree of its own, measured
        // from its seed commit.
        match super::rework_workspace::prepare(app, &mut run) {
            Some(path) => Some(path),
            None => return,
        }
    } else {
        None
    };
    // GRD-FR-XRDY: the gate is taken again at the claim, because the branch may
    // have moved between the queue's offer and now. A held run stays queued.
    if let Some(target) = run.direct_target.as_ref() {
        let hold = crate::graduation::dispatch_hold(target);
        if hold.is_some() {
            crate::graduation::record_hold(app, run_id, hold);
            return;
        }
        crate::graduation::record_hold(app, run_id, None);
        run.target_hold = None;
    }
    let worktree = match merge_worktree.clone() {
        Some(path) => Some(path),
        None => stream_worktree(app, &run),
    };
    let Some(worktree) = worktree else {
        // GXD-FR-TJRV: the phase the run stopped in stays the phase it
        // resumes at, so a missing working copy does not move it.
        let resume_part =
            run.checkpoint.resume_part.clone().unwrap_or_else(|| phases::PART_WORK.to_string());
        let (code, message, clears_by) = if run.is_direct() {
            (
                "direct_worktree_missing",
                "The worktree this run works in is not there.",
                "Restore the worktree, then continue the run.",
            )
        } else {
            (
                "stream_missing",
                "The work stream's working copy is not there.",
                "Discard this run. The stream is then removed.",
            )
        };
        let _ = transitions::block(app, &mut run, code, message, clears_by, &resume_part);
        return;
    };

    // GRD-FR-HQPD / GRD-FR-YBUM: work the author left standing becomes the
    // run's starting point, and the revision it lands on is the base every
    // commit this run makes is measured from.
    if run.base_commit.is_none() && !run.is_merge() && !run.is_change_rework() {
        if let Err(reason) = establish_base(app, &mut run, &worktree, &cancellation) {
            let _ = transitions::block(
                app,
                &mut run,
                "base_commit_failed",
                reason,
                "Commit or discard the work standing in the stream, then continue.",
                phases::PART_WORK,
            );
            return;
        }
    }

    // AWK-FR-AUXP: a maintainer attempt brings the stream up to date first.
    if !crate::graduation::assist::prepare_attempt(app, &mut run, &worktree) {
        return;
    }
    // AWK-FR-VKTD: a clean update needs no turn. A run that the author stopped goes
    // on to the loop, which ends it.
    if cancellation_reason(app, run_id, &cancellation).is_none()
        && crate::graduation::assist::finish_clean_update(app, &mut run, &worktree)
    {
        return;
    }

    // GRS-FR-EIXS: a required stream that cannot be written stops the run before
    // anything else happens, so this is the first thing the loop does.
    let dispatched = StructuredEvent::new(GraduationLogProducer::QueueWait, "run dispatched")
        .with("stream", run.target_label())
        .with("pass", run.pass());
    if !logs::emit(app, &mut run, dispatched) {
        return;
    }
    // OFP-FR-BZDP: an OpenSpec run's image is probed before its first turn.
    if !super::image_probe::probe_before_dispatch(app, &mut run, &cancellation, dispatch).await {
        return;
    }

    // GXD-FR-TJRV: a run that stopped in the review resumes there. The work did
    // not change while the run rested, so a work turn would spend a container to
    // decide again what nobody reported a problem with — which is the reasoning
    // the verdict-refusal loop below already stands on.
    let mut resume_at_review = run.checkpoint.resume_part.as_deref() == Some(phases::PART_REVIEW);
    // GRD-FR-JSBE: a merge run whose apply was blocked resumes at the apply. No
    // turn is dispatched and no pass is spent.
    let mut resume_at_apply =
        run.is_merge() && run.checkpoint.resume_part.as_deref() == Some(phases::PART_APPLY);
    // OCR-FR-PBKH: a rework run whose finish was blocked resumes at the
    // finish, with no turn and no pass. OPU-FR-BKZX: so does an apply run
    // whose plan update recording was blocked.
    let resume_at_record =
        run.is_change_run() && run.checkpoint.resume_part.as_deref() == Some(phases::PART_RECORD);
    // POD-FR-HERX / GRD-FR-XVUD: a run that stopped in `proving` resumes at the
    // proof step. Its work is committed, so no work turn and no review runs.
    let resume_at_proof = run.checkpoint.resume_part.as_deref() == Some(phases::PART_PROOF);
    // The pointer is spent the moment it is read. Leaving it set would make a
    // later interruption of this same run skip a work turn it never stopped in.
    if run.checkpoint.resume_part.is_some() {
        run.checkpoint.resume_part = None;
        let _ = crate::graduation::save_run_logged(app, &mut run, "drive::drive");
    }
    if resume_at_proof {
        if transitions::transition(app, &mut run, GraduationRunState::Proving).is_ok() {
            let driver = super::proof_step::ProofDriver::Loop;
            super::proof_step::prove(app, &mut run, &worktree, &cancellation, dispatch, driver)
                .await;
        }
        return;
    }
    loop {
        if let Some(reason) = cancellation_reason(app, run_id, &cancellation) {
            abandon(app, &mut run, &worktree, Stop::of_reason(reason));
            return;
        }
        if resume_at_apply {
            resume_at_apply = false;
            match merge_drive::apply_again(app, &mut run, &worktree) {
                Step::Stop => return,
                Step::Continue => continue,
            }
        }
        if resume_at_record {
            if run.is_change_apply() {
                super::plan_record::record_again(app, &mut run, &worktree);
            } else {
                super::rework_finish::finish_again(app, &mut run, &worktree);
            }
            return;
        }
        if !resume_at_review {
            match super::work_turn::work_turn(app, &mut run, &worktree, &cancellation, dispatch)
                .await
            {
                Step::Stop => return,
                Step::Continue => {}
            }
        }
        // Spent. Only the first turn of a resumed run skips the work.
        resume_at_review = false;
        // A run stopped during its work turn does not spend a review container
        // on work nobody is waiting for.
        if let Some(reason) = cancellation_reason(app, run_id, &cancellation) {
            abandon(app, &mut run, &worktree, Stop::of_reason(reason));
            return;
        }
        match review_turn(app, &mut run, &worktree, &cancellation, dispatch).await {
            Step::Stop => return,
            Step::Continue => {}
        }
    }
}

/// GRL-FR-KWNP: the bounds this dispatch runs under, read before it is made.
///
/// Reading here rather than once per run is what makes a correction the author
/// makes while a run rests reach that run. The window of GXD-FR-PWYD is
/// recomputed from what was just read and persisted with it, so what a surface
/// renders as the run's pass bound and what the loop counts against are one
/// value.
pub(super) fn settings_for_dispatch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    part: &str,
) -> settings::LoopSettings {
    let settings = refresh_window(app, run);
    logging::log_debug(
        app,
        &crate::logging::BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation read the bounds for a turn",
        log_fields! {
            "run_id" => run.id.clone(),
            "part" => part.to_string(),
            "stage_time_limit_ms" => settings.stage_time_limit_ms as i64,
            "total_time_limit_ms" => settings.total_time_limit_ms as i64,
            "turn_time_used_ms" => run.turn_time_used_ms as i64,
            "pass_budget" => settings.pass_budget as i64,
            "pass_limit" => run.checkpoint.pass_limit as i64,
        },
    );
    settings
}

/// GXD-FR-PWYD: recompute the run's budget window from the settings as they
/// stand, and persist it with the run.
fn refresh_window<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> settings::LoopSettings {
    // A store that cannot be read leaves the loop at its own bounds rather than
    // stopping a turn that would otherwise have run — but it is reported, since
    // the window it produces is narrower than the one the project configured
    // and nothing else would say why.
    let settings = match settings::LoopSettings::try_read(app) {
        Ok(settings) => settings,
        Err(reason) => {
            logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not read the project's bounds and used its own",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            );
            settings::LoopSettings::default()
        }
    };
    let floor = run.pass_floor();
    let limit = settings.pass_limit_for(run);
    if run.checkpoint.pass_floor != floor || run.checkpoint.pass_limit != limit {
        run.checkpoint.pass_floor = floor;
        run.checkpoint.pass_limit = limit;
        if let Err(reason) = crate::graduation::save_run(app, run) {
            logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not persist a run's pass budget window",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            );
        }
    }
    settings
}

/// GLG-FR-ZJTP: whether the turn about to start is a saved correction.
pub(super) fn pending_correction(run: &GraduationRun, part: &str) -> bool {
    run.checkpoint.answer_correction.as_ref().is_some_and(|pending| pending.part == part)
}

/// GOB-FR-XYCY: the prompt this pass is asked to answer.
///
/// The captured prompt on the first pass, and the review's own instruction on a
/// later one. What the pass record must not hold is `work.md`: that instruction
/// is identical for every run and every project (GRL-FR-DXLU), so a record
/// carrying it would say nothing about this pass.
pub(super) fn pass_task(run: &GraduationRun) -> String {
    run.checkpoint.loop_instruction.clone().unwrap_or_else(|| run.input.prompt.clone())
}

/// GRL-FR-OTRH / GRL-FR-YKRI: the turn that judges what the work turn wrote,
/// in a throwaway checkout of its own.
/// GRL-FR-YKRI: remove the review checkout, and report a release that does
/// not finish rather than drop it. What it leaves standing is what the next
/// turn's `create` fails on, so a silent failure here is read as a failure one
/// turn later and in another place.
fn release_review_checkout<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    worktree: &std::path::Path,
) {
    if let Err(reason) = review_checkout::release(app, run, worktree) {
        logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation could not remove a review checkout",
            log_fields! {
                "run_id" => run.id.clone(),
                "reason" => reason,
            },
        );
    }
}

async fn review_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &std::path::Path,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) -> Step {
    // GRD-FR-XHSE: a merge run checks its pinned tips before every dispatch. A
    // restart goes on with a work turn (GRD-FR-VVFL).
    match merge_restart::check_tips(app, run, worktree, merge_restart::Phase::Review) {
        merge_restart::Tips::Stand => {}
        merge_restart::Tips::Restarted => return Step::Continue,
        merge_restart::Tips::Stopped => return Step::Stop,
    }
    // GRL-FR-WOBK: a run with no total time left does not enter the review.
    let bounds = settings::LoopSettings::read(app);
    if time_budget::rest_if_spent(app, run, &bounds, phases::PART_REVIEW) {
        return Step::Stop;
    }
    // GRL-FR-WCZE: a cancelled loop does not move the run into the review.
    if let Some(reason) = cancellation_reason(app, &run.id, cancellation) {
        abandon(app, run, worktree, Stop::of_reason(reason));
        return Step::Stop;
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

    // GRL-FR-TVXI: a verdict the application cannot read is refused whole and
    // **the review is asked again**. Asking is what the loop does here rather
    // than falling out to a further work turn: the work has not changed, so a
    // work turn would spend a container and a pass re-deciding work nobody
    // reported a problem with.
    // GRL-FR-CDNI: the validation of the last review checkout, for the gate.
    let mut validation: Option<crate::openspec::ChangeValidation>;
    // GRL-FR-BHGJ: the task progress of an apply run, for the gate.
    let mut progress: Option<crate::openspec::ApplyInstructions>;
    // GRL-FR-ZFMZ: the specs validation of a merge review, for the gate.
    let mut specs: Option<crate::openspec::ProjectValidation>;
    let (verdict, summary) = loop {
        // GRD-FR-XHSE: a review that is asked again is a dispatch of its own.
        if run.checkpoint.verdict_refusals > 0 {
            match merge_restart::check_tips(app, run, worktree, merge_restart::Phase::Review) {
                merge_restart::Tips::Stand => {}
                merge_restart::Tips::Restarted => return Step::Continue,
                merge_restart::Tips::Stopped => return Step::Stop,
            }
        }
        let settings = settings_for_dispatch(app, run, phases::PART_REVIEW);
        // A budget the author lowered while the work turn ran rests the run,
        // exactly as it does before a work turn. The review's own bound below
        // is about what the verdict may start, not about what may run now.
        if run.pass_beyond_window() {
            rest_for_author(app, run);
            return Step::Stop;
        }
        // GRL-FR-WOBK: a run with no total time left dispatches no review.
        if time_budget::rest_if_spent(app, run, &settings, phases::PART_REVIEW) {
            return Step::Stop;
        }
        let mut input =
            task_input::compose_input(run, phases::PART_REVIEW, task_input::PURPOSE_GENERATE);
        if run.checkpoint.verdict_refusals > 0 {
            // The turn is told what could not be read and what to send instead,
            // so it is given the correction rather than the fault.
            input.correction = prompts::prompt_section(&prompts::REFUSALS, REFUSAL_REVIEW_RESULT);
        }
        if let Err(reason) = input.validate(run.checkpoint.pass_limit) {
            note_blocked(app, run, "task_invalid");
            let _ = transitions::block(
                app,
                run,
                "task_invalid",
                reason,
                "Continue the run.",
                phases::PART_REVIEW,
            );
            return Step::Stop;
        }
        run.review_turns += 1;
        if !logs::emit(
            app,
            run,
            StructuredEvent::new(GraduationLogProducer::ReviewTurn, "review turn started")
                .with("turn", run.review_turns)
                .with(
                    "corrected",
                    run.checkpoint.verdict_refusals > 0
                        || pending_correction(run, phases::PART_REVIEW),
                ),
        ) {
            return Step::Stop;
        }

        // GRL-FR-YKRI: the reviewer stands in a throwaway checkout holding the
        // run's change set and the check folder, removed when the turn ends.
        // Nothing it writes reaches the stream.
        let checkout = match review_checkout::create(app, run, worktree) {
            Ok(path) => path,
            Err(reason) => {
                logging::log_error(
                    app,
                    &crate::logging::BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "graduation could not make a review checkout",
                    log_fields! { "run_id" => run.id.clone(), "reason" => reason.clone() },
                );
                note_blocked(app, run, "review_checkout_failed");
                let _ = transitions::block(
                    app,
                    run,
                    "review_checkout_failed",
                    reason,
                    "Continue the run to try the review again.",
                    phases::PART_REVIEW,
                );
                return Step::Stop;
            }
        };
        // GRL-FR-FESZ: the review is told where the check report is, or that
        // there is none.
        let checks = checks_folder::report_ref(&checkout);
        if checks == checks_folder::MISSING {
            logging::log_info(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation review has no check report",
                log_fields! { "run_id" => run.id.clone(), "part" => phases::PART_REVIEW },
            );
        }
        input.checks = Some(checks);
        // GRL-FR-ZTQI: read here, so an edit made while the run rested counts.
        input.reported_checks = super::check_tree::reported(worktree, run);
        // GRL-FR-CDNI, GRL-FR-KDYL: a propose run's change is validated in this
        // checkout before the review turn, which reads the result as evidence.
        match openspec_review::validation(app, run, &checkout).await {
            Ok(result) => {
                input.openspec_validation.clone_from(&result);
                validation = result;
            }
            Err(()) => {
                release_review_checkout(app, run, worktree);
                return Step::Stop;
            }
        }
        // GRL-FR-BHGJ: and an apply run's task progress, in the same checkout.
        match change_review::apply_progress(app, run, &checkout).await {
            Ok(result) => {
                input.openspec_apply_progress.clone_from(&result);
                progress = result;
            }
            Err(()) => {
                release_review_checkout(app, run, worktree);
                return Step::Stop;
            }
        }
        // GRL-FR-ZDNL, GRL-FR-AGOA: and a merge review's specs validation.
        match merge_specs_review::specs_validation(app, run, &checkout).await {
            Ok(result) => {
                input.openspec_specs_validation.clone_from(&result);
                specs = result;
            }
            Err(()) => {
                release_review_checkout(app, run, worktree);
                return Step::Stop;
            }
        }
        let bound = settings.turn_bound(run.turn_time_used_ms);
        let turn = TurnRequest {
            execution_directory: &checkout,
            part: phases::PART_REVIEW,
            input,
            bound,
            resume: None,
        };
        // GRL-FR-QKDC: the correction runs inside the checkout's lifetime, so it
        // stands in the directory of the review it corrects.
        let corrected =
            corrections::execute_with_correction(app, run, turn, cancellation, dispatch).await;
        // GRL-FR-YKRI: removed when the turn ends, whatever it decided.
        release_review_checkout(app, run, worktree);

        let (outcome, bound) = match corrected {
            Corrected::Settle(outcome, bound) => (*outcome, bound),
            Corrected::Stopped => return Step::Stop,
            Corrected::Restarted => return Step::Continue,
        };
        let execution = match settle_execution(
            app,
            run,
            worktree,
            outcome,
            GraduationEscalationOrigin::Review,
            bound,
        ) {
            Some(execution) => execution,
            None => return Step::Stop,
        };
        // GRL-FR-ECES: the verdict is read without the summary, and the summary
        // on its own after it, so a bad summary never refuses a verdict.
        // OPU-FR-EPXL: a `plan` finding counts only in an apply review.
        if let Some(verdict) =
            read_verdict(run, &execution).map(|v| super::plan_turns::normalized(run, v))
        {
            let summary = read_run_summary(app, run, &verdict, &execution);
            keep_behaviors(app, run, &execution);
            break (verdict, summary);
        }
        // GRL-FR-HXQP: a wrong re-check of the open findings has a name of its
        // own, also where no correction turn ran for it.
        let refusal = prior_refusal(run, &execution).map_or("unreadable", |r| r.as_str());
        run.checkpoint.verdict_refusals += 1;
        if !logs::emit(
            app,
            run,
            StructuredEvent::new(GraduationLogProducer::ReviewTurn, "review verdict refused")
                .at_level(GraduationLogLevel::Warn)
                .with("refusals", run.checkpoint.verdict_refusals)
                .with("refusal", refusal),
        ) {
            return Step::Stop;
        }
        logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation could not read a review verdict",
            log_fields! {
                "run_id" => run.id.clone(),
                "refusals" => run.checkpoint.verdict_refusals as i64,
                "refusal" => refusal,
            },
        );
        let _ = crate::graduation::save_run_logged(app, run, "drive::review_turn");
        if run.checkpoint.verdict_refusals >= phases::VERDICT_REFUSAL_BOUND {
            note_blocked(app, run, "review_verdict_invalid");
            let _ = transitions::block(
                app,
                run,
                "review_verdict_invalid",
                "The review did not answer with a verdict this application can read.",
                "Continue the run to ask for the review again.",
                phases::PART_REVIEW,
            );
            return Step::Stop;
        }
    };
    run.checkpoint.verdict_refusals = 0;
    // GXD-FR-XPUR: answers a review asked for were delivered into this review,
    // and it returned a verdict, so no later turn carries them again.
    run.checkpoint.pending_escalation_answers.clear();
    // GRL-FR-QZFB: the review got past what blocked it, so a later block on
    // another condition is a first attempt rather than a second.
    transitions::clear_block_count(run);
    let unresolved = verdict.prior_findings.iter().filter(|p| p.is_unresolved()).count();
    if !logs::emit(
        app,
        run,
        StructuredEvent::new(GraduationLogProducer::ReviewTurn, "review verdict")
            .with(
                "verdict",
                match verdict.verdict {
                    ReviewOutcome::Ready => "ready",
                    ReviewOutcome::Revise => "revise",
                },
            )
            .with("findings", verdict.findings.len() as u64)
            .with("resolved", (verdict.prior_findings.len() - unresolved) as u64)
            .with("unresolved", unresolved as u64),
    ) {
        return Step::Stop;
    }
    // GXD-FR-TBOW: the record is durable, and the verdict has had no effect yet.
    dispatch.review_verdict_recorded();

    // GRL-FR-UQNV: two findings or fewer, new and unresolved ones together,
    // all minor, end the loop as `ready` does. They are recorded as advisory remarks and no further turn is
    // composed.
    //
    // GRL-FR-MRVK: the rule does not apply to a merge review. Every `revise`
    // verdict of one starts another pass or rests the run for the author.
    // OPU-FR-FDCW: nor to a verdict that holds a `plan` finding.
    let plans = super::plan_turns::holds_plan_finding(run, &verdict);
    let standing = run.checkpoint.standing_severities(&verdict);
    let advisory = !run.is_merge()
        && !plans
        && verdict.verdict == ReviewOutcome::Revise
        && standing.len() <= 2
        && standing.iter().all(|severity| *severity == ReviewSeverity::Minor);
    // GRL-FR-HSZD: a change that does not validate never ends the loop.
    let ends_as_ready = verdict.verdict == ReviewOutcome::Ready || advisory;
    let gated =
        openspec_review::gate_verdict(run, verdict.clone(), ends_as_ready, validation.as_ref());
    // GRL-FR-EQDL, GRL-FR-XNBQ: the gate of an OpenSpec change run.
    let gated = if gated == verdict {
        change_review::gate_change_verdict(
            run,
            worktree,
            gated,
            ends_as_ready,
            validation.as_ref(),
            progress.as_ref(),
        )
    } else {
        gated
    };
    // GRL-FR-ZFMZ: the gate of a merge review in OpenSpec mode.
    let gated = if gated == verdict {
        merge_specs_review::gate_merge_verdict(run, gated, specs.as_ref())
    } else {
        gated
    };
    let replaced = gated != verdict;
    // The record is written before the verdict changes the run, so a log that
    // cannot be written leaves nothing of the verdict behind (GRL-FR-PUSL).
    if replaced
        && !logs::emit(
            app,
            run,
            StructuredEvent::new(GraduationLogProducer::ReviewTurn, "openspec review replaced")
                .at_level(GraduationLogLevel::Warn)
                .with("findings", 1u64),
        )
    {
        return Step::Stop;
    }
    let mut verdict = gated;
    let advisory = advisory && !replaced;
    // GRL-FR-PUSL: the statuses and the new IDs join the run here, and the
    // write that records the verdict below saves them with it.
    let pass = run.pass();
    run.checkpoint.record_findings(pass, &mut verdict, advisory);
    // OPU-FR-FDCW: plan findings start no pass, and get a plan correction turn.
    if plans {
        return super::plan_turns::route_plan_findings(app, run, &verdict);
    }
    if verdict.verdict == ReviewOutcome::Ready || advisory {
        run.observability.settle_pass(&verdict, advisory, None, crate::notes::now_rfc3339());
        // GRD-FR-AQNW: the counterpart of the commit of a task run, for a merge
        // run, is the apply of the merge onto the base branch.
        if run.is_merge() {
            return merge_drive::finish_merge(app, run, worktree);
        }
        // OCR-FR-ZNJT: the counterpart of the commit, for a rework run, is its
        // finish.
        if run.is_change_rework() {
            return super::rework_finish::finish(app, run, worktree, summary, &verdict);
        }
        // AWK-FR-PVGT: an attempt commits, pushes and waits again. It makes no
        // proof step (AWK-FR-NEPD).
        if run.attempt().is_some() {
            return match crate::graduation::assist::finish_attempt(app, run, worktree) {
                crate::graduation::assist::Finished::Done => Step::Stop,
                crate::graduation::assist::Finished::Markers(paths) => {
                    revise_for_markers(app, run, paths)
                }
            };
        }
        // GRD-FR-UUGP: a task run that is not a direct run keeps the run
        // summary of its `ready` review. An advisory end is a `revise` verdict,
        // which carries none.
        let summary = summary.filter(|_| !run.is_direct() && !run.is_taskless());
        // GRD-FR-YTVE / GXD-FR-KOEX: a run that moved to `proving` makes its
        // proof turn now.
        if finish(app, run, worktree, summary) {
            let driver = super::proof_step::ProofDriver::Loop;
            super::proof_step::prove(app, run, worktree, cancellation, dispatch, driver).await;
        }
        return Step::Stop;
    }
    revise_or_rest(app, run, &verdict)
}

/// AWK-FR-EDVC: a `ready` review left a conflict marker, so the verdict is one
/// that asks for the paths to be settled.
fn revise_for_markers<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    paths: Vec<String>,
) -> Step {
    let mut verdict = ReviewVerdict {
        prior_findings: run
            .observability
            .passes
            .last()
            .map(|record| record.prior_findings.clone())
            .unwrap_or_default(),
        verdict: ReviewOutcome::Revise,
        rationale: "A conflict marker still stands in a path Git could not merge.".to_string(),
        findings: vec![ReviewFinding {
            id: None,
            kind: None,
            severity: ReviewSeverity::Critical,
            description: format!("A conflict marker still stands in {}.", paths.join(", ")),
            affected_files: paths,
            correction: "Settle each of these paths so that one version stands and no conflict marker remains."
                .to_string(),
        }],
    };
    let pass = run.pass();
    run.checkpoint.record_findings(pass, &mut verdict, false);
    revise_or_rest(app, run, &verdict)
}

/// GRL-FR-GQAB / GRL-FR-ARPX: a review that asked for changes starts the next
/// pass while the budget holds one, and rests the run for the author where it
/// does not.
///
/// A merge run reaches this from a `ready` review too, where the apply found a
/// conflict marker the review missed (GRL-FR-NDHW). The findings of `verdict`
/// are in the findings ledger already.
pub(super) fn revise_or_rest<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    verdict: &ReviewVerdict,
) -> Step {
    // GRL-FR-GQAB: the open findings travel whole into the next work turn.
    let instruction = compose_instruction(run.checkpoint.open_findings());
    // GXD-FR-WRVH: the findings join the run's review history, with the pass of
    // the review that found them.
    let pass = run.pass();
    run.checkpoint.review_history.extend(
        verdict
            .findings
            .iter()
            .map(|finding| ReviewHistoryEntry { pass, finding: finding.clone() }),
    );
    let at = crate::notes::now_rfc3339();
    run.observability.settle_pass(verdict, false, Some(instruction.clone()), at);
    run.checkpoint.loop_instruction = Some(instruction);

    if run.pass() >= run.checkpoint.pass_limit.max(1) {
        rest_for_author(app, run);
        return Step::Stop;
    }
    // GRL-FR-ARPX: this is the one place a pass advances.
    run.checkpoint.pass = run.pass() + 1;
    let _ = crate::graduation::save_run_logged(app, run, "drive::revise_or_rest");
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Working,
        observability::StageReason::ReviewRevision,
    );
    Step::Continue
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GOB-FR-XYCY: what a pass records as its task is the prompt it answers.
    ///
    /// The three shapes a checkpoint takes, rather than the call graph that
    /// produces them: what a pass holds must follow from the run's own record,
    /// so a later path that sets an instruction earlier cannot quietly relabel
    /// the first pass.
    #[test]
    fn a_pass_answers_the_captured_prompt_until_a_review_says_otherwise() {
        let mut run = GraduationRun::new_for_test("g1", "d1", "2026-09-06T09:00:00Z");
        run.input.prompt = "Add the empty state to the panel.".into();

        assert_eq!(pass_task(&run), "Add the empty state to the panel.");

        run.checkpoint.loop_instruction = Some("Put the empty state back.".into());
        assert_eq!(pass_task(&run), "Put the empty state back.");

        // An instruction is what a pass answers whatever pass it is on, so a
        // resumed run reads back the instruction it was given.
        run.checkpoint.pass = 2;
        assert_eq!(pass_task(&run), "Put the empty state back.");

        run.checkpoint.loop_instruction = None;
        assert_eq!(pass_task(&run), "Add the empty state to the panel.");
    }
}
