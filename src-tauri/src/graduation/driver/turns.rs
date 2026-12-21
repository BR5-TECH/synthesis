//! What a completed turn means for the run, and what it leaves behind
//! (`GRD-graduation.md` GRD-FR-ARLT, GRD-FR-SWOJ, `GXD-graduation-execution.md`
//! GXD-FR-LBYG, GXD-FR-XEUX).
//!
//! Split out of the loop itself so `drive.rs` holds the two phases and their
//! order, and this file holds what one turn's outcome is read as. The loop is
//! unchanged by the move: the module root re-exports nothing, and every name
//! here is reached from `drive` alone.

use super::settings::TurnBound;
use super::stops::{self, Stop};
use super::*;
use crate::graduation::commit;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::project_scope::ProjectStores;
use std::path::{Path, PathBuf};

/// GXD-FR-LBYG / GXD-FR-XPUR: what a completed work turn leaves on the run.
pub(super) fn record_turn_end<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &PathBuf,
) {
    // GXD-FR-LBYG: what changed is read from the working copy, never from what
    // the agent said it did.
    run.checkpoint.changed_paths = changed_paths(worktree, run);
    let (hidden, omitted) = hidden_paths(worktree, run);
    run.checkpoint.hidden_paths = hidden;
    run.checkpoint.hidden_paths_omitted = omitted;
    // GXD-FR-XPUR: the answers were delivered into the turn that asked, and
    // that turn has now ended. Left standing they would be sent again by every
    // later turn of the run, which would also keep resuming the session of the
    // turn that asked — and would make the revise purpose unreachable for the
    // rest of the run.
    run.checkpoint.pending_escalation_answers.clear();
    run.checkpoint.resume = None;
    // OPU-FR-SKTV: the plan update context went into this turn alone.
    if run.checkpoint.plan.next_turn.take().is_some() {
        crate::graduation::plan_updates::forget_reads(&run.id);
    }
    // GRL-FR-QZFB: the turn ran, so whatever blocked the run before it is
    // behind the run rather than in front of it.
    transitions::clear_block_count(run);
    // The turn's own output went to the source stream from the thread that
    // read it, so the record is brought up to what both threads wrote before
    // it is saved.
    logs::refresh(app, run);
    let _ = crate::graduation::save_run_logged(app, run, "turns::record_turn_end");
}

/// The outcomes every turn shares, and what each rests the run on.
///
/// `bound` is the effective timeout the turn was dispatched under, so a
/// timeout names the limit the turn actually reached (GXD-FR-WJOW), and says
/// whether the total time ended it (GRL-FR-WZTE).
pub(super) fn settle_execution<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    outcome: Result<AgentExecution, AgentExecutionError>,
    origin: GraduationEscalationOrigin,
    bound: TurnBound,
) -> Option<AgentExecution> {
    settle_execution_with(app, run, worktree, outcome, origin, bound, true)
}

/// [`settle_execution`], where `escalations` says whether an ordinary
/// escalation is recorded. A plan correction turn records none: its every
/// answer but a plan update rests the run on `plan_findings` (OPU-FR-QKLX).
/// A plan update is never recorded here: the work turn reads it in place of
/// the check gate (OPU-FR-MBIY).
pub(super) fn settle_execution_with<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    outcome: Result<AgentExecution, AgentExecutionError>,
    origin: GraduationEscalationOrigin,
    bound: TurnBound,
    escalations: bool,
) -> Option<AgentExecution> {
    let limit_ms = bound.limit_ms;
    // GRD-FR-EWTN: a run discarded while its turn ran takes nothing of what the
    // turn answered, and nothing is saved over the discarded record.
    if discarded_meanwhile(app, run) {
        return None;
    }
    // GRD-FR-PDNY: a container that may still run rests the run, whatever the
    // turn answered and whatever a later command wrote.
    if super::moved_on::container_left(&outcome) {
        if let Err(AgentExecutionError::DurableOutputFailed(failure)) = &outcome {
            logs::note_durable_failure(app, run, failure);
        }
        super::moved_on::rest_on_running_container(app, run);
        return None;
    }
    // GRD-FR-HRXA: a run a later command moved on takes nothing of what the
    // turn answered either. Only the turn's commit is recorded.
    if super::moved_on::moved_on(app, run).is_some() {
        abandon(
            app,
            run,
            worktree,
            Stop::of_reason(GraduationInterruptionReason::RetryableFailure),
        );
        return None;
    }
    // GRD-FR-MDQZ / GRD-FR-TWMA: a stop the author or the application made
    // while the turn ran stands, whatever the turn answered.
    if let Some(reason) = stored_stop_reason(app, &run.id) {
        let stop = match &outcome {
            Ok(execution) => Stop::of_reason_with(reason, stops::facts_of(execution, limit_ms)),
            Err(_) => Stop::of_reason(reason),
        };
        abandon(app, run, worktree, stop);
        return None;
    }
    // GXD-FR-FFJU: a turn that did not complete withdraws its open tool-form
    // escalation. Its pending answers stay for the next turn of the phase.
    let completed =
        matches!(&outcome, Ok(execution) if execution.process_outcome == ProcessOutcome::Completed);
    // GXD-FR-SDJY: answers given after the wait of this turn.
    let late = crate::graduation::live_escalation::take_late_answers(&run.id);
    if !completed {
        super::tool_escalation::withdraw(app, run);
        if !late.is_empty() {
            run.checkpoint.pending_escalation_answers = late.clone();
        }
    }
    match outcome {
        Ok(execution) => match &execution.process_outcome {
            ProcessOutcome::Completed
                if super::tool_escalation::settle(app, run, &execution, origin, late.clone()) =>
            {
                None
            }
            ProcessOutcome::Completed => {
                let response = execution.response.as_ref();
                // GRL-FR-VBCL: an escalation ends the turn without a review.
                let escalation = response.and_then(|r| r.escalation.as_ref());
                if let Some(escalation) = escalation.filter(|e| escalations && !e.is_plan_update())
                {
                    let questions = escalation
                        .questions
                        .iter()
                        .enumerate()
                        .map(|(index, question)| GraduationEscalationQuestion {
                            position: index as u32 + 1,
                            question: question.question.clone(),
                            options: question
                                .options
                                .iter()
                                .map(|option| GraduationProposedResponse {
                                    answer: option.answer.clone(),
                                    summary: option.summary.clone(),
                                    description: option.description.clone(),
                                })
                                .collect(),
                        })
                        .collect::<Vec<_>>();
                    if crate::graduation::validate_escalation_request(
                        &escalation.reason,
                        &questions,
                    )
                    .is_ok()
                    {
                        // GXD-FR-XPUR: a review's answers go into a fresh review
                        // turn, so its session is not kept and the run resumes
                        // at the review rather than at a work turn.
                        let resume = if origin == GraduationEscalationOrigin::Review {
                            run.checkpoint.resume_part = Some(phases::PART_REVIEW.to_string());
                            None
                        } else {
                            // EAC-FR-21 / EAC-FR-IGXZ: the session the run
                            // reported, which the executor completed, before
                            // the one the agent wrote into its envelope. An
                            // agent rarely knows its own session identifier.
                            super::work_turn::session_of(&execution)
                        };
                        let _ = crate::graduation::record_escalation(
                            app,
                            run,
                            escalation.reason.clone(),
                            questions,
                            origin,
                            resume,
                        );
                        let _ =
                            transitions::transition(app, run, GraduationRunState::AwaitingAuthor);
                        return None;
                    }
                }
                // GRL-FR-DNKA: the account of a work turn is read where the
                // check gate accepts its answer (`work_turn`).
                Some(execution)
            }
            // GRD-FR-SWOJ: a turn that stopped without a review has whatever it
            // wrote committed, so the stream is left usable by the run behind
            // it rather than carrying work nothing accounts for.
            //
            // GXD-FR-UZHX: a stop the author or the application recorded wins,
            // so a pause that races the time limit reads as the pause. Otherwise
            // the run rests on the reason that names how the turn ended.
            // GRL-FR-WZTE: a turn the remaining total time ended rests the run
            // for the author rather than interrupting it. A stop the author
            // or the application recorded still wins.
            ProcessOutcome::Timeout
                if bound.total_governs && cancellation_reason_of(app, &run.id).is_none() =>
            {
                super::time_budget::rest_on_total_time(app, run, worktree, &execution, bound);
                None
            }
            _ => {
                let stop = match cancellation_reason_of(app, &run.id) {
                    Some(reason) => {
                        Stop::of_reason_with(reason, stops::facts_of(&execution, limit_ms))
                    }
                    None => stops::stop_of_execution(&execution, limit_ms).unwrap_or_else(|| {
                        Stop::of_reason(GraduationInterruptionReason::RetryableFailure)
                    }),
                };
                logging::log_warn(
                    app,
                    &crate::logging::BUFFER,
                    &[Domain::Ai, Domain::Backend],
                    "graduation turn stopped without an answer",
                    log_fields! {
                        "run_id" => run.id.clone(),
                        "reason" => stop.reason.as_str(),
                        "process_outcome" => execution.process_outcome.as_str(),
                        "duration_ms" => execution.duration_ms as i64,
                        "limit_ms" => limit_ms as i64,
                        "exit_code" => execution.exit_code,
                    },
                );
                abandon(app, run, worktree, stop);
                None
            }
        },
        // GLG-FR-UCRL / GXD-FR-MMFM: the executor stopped the turn because the
        // run's activity could not be kept. The run rests on
        // `log_persistence_failed` and names the failure, whatever outcome the
        // stopped container reported.
        Err(AgentExecutionError::DurableOutputFailed(failure)) => {
            logging::log_error(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation stopped a turn because its activity could not be kept",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "code" => failure.code.clone(),
                },
            );
            logs::note_durable_failure(app, run, &failure);
            abandon(
                app,
                run,
                worktree,
                Stop::of_reason(GraduationInterruptionReason::LogPersistenceFailed),
            );
            None
        }
        Err(error) => {
            // GXD-FR-XEUX: the seam ends no run. Every pre-launch error rests
            // it instead, so a machine that could not start a container leaves
            // something to continue.
            //
            // GXD-FR-WJOW: the author reads one sentence for the kind of error;
            // its full text goes to the application log alone.
            let mut fields = log_fields! {
                "run_id" => run.id.clone(),
                "kind" => stops::launch_error_kind(&error),
            };
            if let Some(text) = stops::launch_error_text(&error) {
                fields.insert("error".to_string(), text.into());
            }
            logging::log_error(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not launch a turn",
                fields,
            );
            abandon(app, run, worktree, stops::stop_of_launch_error(&error, limit_ms));
            None
        }
    }
}

/// GRD-FR-ARLT: a review that let the work through commits it onto the stream.
///
/// GRD-FR-UUGP: `summary` is recorded as the run's `run_summary` in the write
/// that completes the run, and nowhere earlier. GRD-FR-YTVE: where the proof
/// step applies, the run moves to `proving` in place of `completed`, with the
/// summary already recorded, because the proof turn reads it (POD-FR-AGCE).
/// Answers whether the run is now `proving`.
pub(super) fn finish<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    summary: Option<crate::graduation::RunSummary>,
) -> bool {
    // GRD-FR-VAUE: a direct run commits only on the branch it pinned, in the
    // worktree it pinned. Anything else commits nothing and rests the run.
    if !crate::graduation::commit_target_ok(run, worktree) {
        note_blocked(app, run, "direct_target_changed");
        let _ = transitions::block(
            app,
            run,
            "direct_target_changed",
            "The worktree is no longer on the branch this run was started on, so nothing was committed.",
            "Check the pinned branch out again, then continue the run.",
            phases::PART_REVIEW,
        );
        return false;
    }
    let base = run.base_commit.clone().unwrap_or_default();
    let message = graduation_message(run);
    match commit::commit_run_work(worktree, &base, &message) {
        Ok(Some(committed)) => {
            run.commits.push(committed.revision);
            run.checkpoint.changed_paths = committed.paths;
        }
        Ok(None) => {
            // GRD-FR-WQTN: the branch head already holds the reviewed tree. Where
            // that head is this run's own abandoned turn, the run completes by
            // giving that commit its graduation message.
            let retitled = match run.commits.last() {
                Some(last) => {
                    commit::retitle_head_commit(worktree, last, ABANDONED_TITLES, &message)
                }
                None => Ok(None),
            };
            match retitled {
                Ok(Some(revision)) => {
                    if let Some(slot) = run.commits.last_mut() {
                        *slot = revision;
                    }
                    logging::log_info(
                        app,
                        &crate::logging::BUFFER,
                        &[Domain::Backend],
                        "graduation gave an abandoned turn's commit the run's message",
                        log_fields! { "run_id" => run.id.clone() },
                    );
                }
                Ok(None) => {}
                Err(reason) => {
                    note_blocked(app, run, "commit_failed");
                    let _ = transitions::block(
                        app,
                        run,
                        "commit_failed",
                        reason,
                        "Resolve the stream's state, then continue the run.",
                        phases::PART_REVIEW,
                    );
                    return false;
                }
            }
        }
        Err(reason) => {
            note_blocked(app, run, "commit_failed");
            let _ = transitions::block(
                app,
                run,
                "commit_failed",
                reason,
                "Resolve the stream's state, then continue the run.",
                phases::PART_REVIEW,
            );
            return false;
        }
    }
    let committed = StructuredEvent::new(GraduationLogProducer::Commit, "work committed")
        .with("commits", run.commits.len() as u64)
        .with("paths", run.checkpoint.changed_paths.len() as u64);
    if !logs::emit(app, run, committed) {
        return false;
    }
    // GRD-FR-YTVE / POD-FR-JUWC: the proof step comes after the commit.
    if crate::graduation::proof::step_applies(app, run) {
        run.run_summary = summary;
        run.proof =
            crate::graduation::ProofRecord::of_state(crate::graduation::ProofState::Pending);
        return transitions::transition(app, run, GraduationRunState::Proving).is_ok();
    }
    let _ = transitions::enter_stage(
        app,
        run,
        observability::GraduationVisualStage::Done,
        observability::StageReason::Finished,
    );
    run.run_summary = summary;
    // GRD-FR-PXQN: a direct run records its landing in the write that completes
    // it.
    crate::graduation::landings::record_direct_landing(run);
    let _ = transitions::transition(app, run, GraduationRunState::Completed);
    false
}

/// GRD-FR-SWOJ: the title every abandoned turn's commit opens with.
pub(super) const ABANDONED_TITLE: &str = "Abandoned implementation turn";

/// PVC-FR-ZQRE: the title that an older build gave an abandoned turn's commit.
/// A run that an older build stopped still holds a commit with this title, and
/// GRD-FR-WQTN rewrites that commit too.
const LEGACY_ABANDONED_TITLE: &str = "Abandoned graduation turn";

/// GRD-FR-WQTN: the titles that mark a commit as an abandoned turn.
pub(crate) const ABANDONED_TITLES: &[&str] = &[ABANDONED_TITLE, LEGACY_ABANDONED_TITLE];

/// GRD-FR-SWOJ: a turn that stopped without a review has whatever it wrote
/// committed as an abandoned turn, so the stream is left usable.
pub(super) fn abandon<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    stop: Stop,
) {
    let reason = stop.reason;
    // GRD-FR-EWTN: the turn of a discarded run commits nothing, and its work
    // stays uncommitted in the working copy.
    if discarded_meanwhile(app, run) {
        return;
    }
    // GXD-FR-TJRV: a run the author or the application stopped in the review
    // resumes at the review. The work did not change while it rested.
    if run.state == GraduationRunState::Reviewing && review_resumes_in_place(reason) {
        run.checkpoint.resume_part = Some(phases::PART_REVIEW.to_string());
    }
    // POD-FR-HERX: a run stopped in `proving` resumes at the proof step.
    if run.state == GraduationRunState::Proving {
        run.checkpoint.resume_part = Some(phases::PART_PROOF.to_string());
    }
    let committed = commit_stopped_turn(app, run, worktree);
    // GRD-FR-HRXA: a run a later command moved on keeps the state that command
    // wrote. The loop adds the commit and writes no state.
    if super::moved_on::moved_on(app, run).is_some() {
        super::moved_on::record_commit_only(app, run, committed);
        return;
    }
    let stop = Stop { detail: stops::settled_detail(&stop, committed), ..stop };
    // GLG-FR-RLQZ: the stop is in the run's own log before the run rests. A
    // record that could not be stored has already rested the run on
    // `log_persistence_failed`, which is the stop the author must see first.
    if !stops::note_interrupted(app, run, &stop) {
        return;
    }
    let _ = transitions::interrupt(app, run, reason, stop.detail);
}

/// GRD-FR-SWOJ: commit what a stopped turn wrote as an abandoned turn.
///
/// GXD-FR-WJOW: answers what became of the turn's work, for the detail the
/// author reads. `None` is work that is not committed, for whatever cause.
pub(super) fn commit_stopped_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> Option<bool> {
    // GRD-FR-VAUE: the commit an abandoned turn makes is held to the same pin.
    let pinned = crate::graduation::commit_target_ok(run, worktree);
    if !pinned {
        logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation did not commit a stopped turn: the pinned branch is not checked out",
            log_fields! { "run_id" => run.id.clone() },
        );
    }
    let mut committed = None;
    // A merge run commits nothing at all: what its turn wrote stays in the merge
    // worktree the run owns, and Continue resumes from it (GRD-FR-KZPT). A
    // rework run does the same in its rework worktree (OCR-FR-HFLI).
    let owns_worktree = run.is_merge() || run.is_change_rework();
    if let Some(base) = run.base_commit.clone().filter(|_| pinned && !owns_worktree) {
        // OCR-FR-IWOW: an apply run has no draft, so its title names it.
        let message = format!(
            "{ABANDONED_TITLE}\n\nThis turn of \"{}\" stopped before it was reviewed.",
            run.listing_name()
        );
        match commit::commit_run_work(worktree, &base, &message) {
            Ok(Some(made)) => {
                run.commits.push(made.revision);
                run.checkpoint.changed_paths = made.paths;
                committed = Some(true);
            }
            Ok(None) => committed = Some(false),
            Err(reason) => logging::log_warn(
                app,
                &crate::logging::BUFFER,
                &[Domain::Backend],
                "graduation could not commit what a stopped turn wrote",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            ),
        }
    }
    committed
}

/// Why a cancelled turn was cancelled, or `None` where it was not.
///
/// The token says only that the turn must stop. Who stopped it is what the
/// author is shown, so it is read from the run's own cancellation record rather
/// than assumed to be the author (GRD-FR-MDQZ, GRD-FR-TWMA).
pub(super) fn cancellation_reason<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    cancellation: &CancellationToken,
) -> Option<GraduationInterruptionReason> {
    if !cancellation.is_cancelled() {
        return None;
    }
    Some(
        cancellation_reason_of(app, run_id)
            .unwrap_or(GraduationInterruptionReason::RetryableFailure),
    )
}

/// What the run's own record says stopped it, whatever the token says.
///
/// GRD-FR-MDQZ / GRD-FR-TWMA: a pause, a shutdown and a project change each
/// interrupt the run before its turn returns, and that interruption ends the
/// loop's claim and the in-memory reason with it. The stored interruption is then
/// the only record of who stopped the turn.
pub(super) fn cancellation_reason_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Option<GraduationInterruptionReason> {
    app.try_project_store::<GraduationState>()
        .and_then(|state| state.cancellation_reason(run_id))
        .or_else(|| stored_stop_reason(app, run_id))
}

/// The reason a command already recorded on a run it interrupted while this
/// loop drove it.
///
/// Only the stops a command or a relaunch makes are read. A stored reason of
/// any other kind is one the loop wrote itself on an earlier rest.
fn stored_stop_reason<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Option<GraduationInterruptionReason> {
    let stored = crate::graduation::load_run(app, run_id).ok()?;
    if stored.state != GraduationRunState::Interrupted {
        return None;
    }
    stored.interruption.map(|interruption| interruption.reason).filter(|reason| {
        stops_in_place(*reason) || *reason == GraduationInterruptionReason::ExecutionAbandoned
    })
}

/// GXD-FR-TJRV, GXD-FR-ELUF: the stops after which a run in the review resumes
/// at the review. A review that could not launch ran nothing, and a reviewer
/// that the application lost changed nothing.
fn review_resumes_in_place(reason: GraduationInterruptionReason) -> bool {
    stops_in_place(reason)
        || matches!(
            reason,
            GraduationInterruptionReason::LaunchFailed
                | GraduationInterruptionReason::ExecutionAbandoned
        )
}

/// GXD-FR-TJRV: the stops after which a run resumes at the phase it stood in.
fn stops_in_place(reason: GraduationInterruptionReason) -> bool {
    matches!(
        reason,
        GraduationInterruptionReason::AuthorPause
            | GraduationInterruptionReason::ApplicationShutdown
            | GraduationInterruptionReason::ProjectChanged
    )
}

/// GRD-FR-EWTN: whether the author discarded the run while this loop drove it.
///
/// The store answers, not the copy in hand: the discard is written from
/// another thread while the turn runs.
pub(super) fn discarded_meanwhile<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> bool {
    let ended =
        crate::graduation::load_run(app, &run.id).is_ok_and(|stored| stored.state.is_terminal());
    if ended {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Backend],
            "graduation left the work of an ended run uncommitted",
            log_fields! { "run_id" => run.id.clone() },
        );
    }
    ended
}

/// GRS-FR-EPPM: the run stopped on a condition, recorded against the phase it
/// was standing in.
///
/// A log failure here writes nothing further: the run is already resting on one,
/// and a second attempt would report the same thing twice.
pub(super) fn note_blocked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    code: &str,
) {
    let stage = run.observability.current_stage;
    let event = StructuredEvent::new(GraduationLogProducer::StageTransition, "run blocked")
        .at_level(GraduationLogLevel::Error)
        .leaving(stage)
        .with("code", code.to_string());
    let _ = logs::emit(app, run, event);
}

/// GRL-FR-ARPX: a second review that still asks for revision stops the run for
/// the author rather than starting a third pass.
pub(super) fn rest_for_author<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) {
    if transitions::transition(app, run, GraduationRunState::AwaitingAuthor).is_err() {
        // A rest the record did not take is not one to write a line about.
        return;
    }
    // GRL-FR-XBUE: the run says what it spent, so the author reads a bound
    // rather than a review that stopped for no stated reason. The checkpoint is
    // kept whole, which is what lets Continue resume without repeating a pass.
    //
    // `passes_made` is counted from the window's floor, so a run whose budget
    // the author lowered mid-run reports the passes it actually made rather
    // than the size of the window it ended up under.
    let _ = crate::graduation::logs::emit(
        app,
        run,
        crate::graduation::logs::StructuredEvent::new(
            crate::graduation::logs::GraduationLogProducer::ReviewTurn,
            "run rested for the author",
        )
        .with("reason", REST_PASS_BUDGET_EXHAUSTED)
        .with("pass", run.pass())
        .with("pass_budget", run.pass_budget())
        .with("passes_made", run.pass().saturating_sub(run.pass_floor()).saturating_add(1)),
    );
}

/// GRL-FR-XBUE: why a run whose budget window is spent rests for the author.
pub const REST_PASS_BUDGET_EXHAUSTED: &str = "pass_budget_exhausted";

/// GRD-FR-YBUM / GRD-FR-HQPD: the revision this run is measured from.
///
/// The run's standing-work choice is applied here and nowhere else, so the
/// base commit and what the choice did to the stream are one act.
pub(super) fn establish_base<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &PathBuf,
    cancellation: &CancellationToken,
) -> Result<(), String> {
    let outcome = crate::graduation::standing::apply(app, run, worktree, cancellation)?;
    // A choice that committed nothing, and one that found nothing standing,
    // both measure the run from the revision the branch already holds.
    run.base_commit = Some(match outcome.commit.clone() {
        Some(revision) => revision,
        None => {
            let repo = git2::Repository::open(worktree).map_err(|e| e.to_string())?;
            let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(|e| e.to_string())?;
            head.id().to_string()
        }
    });
    // GRD-FR-KDWA: written before the first turn starts, so a push the remote
    // refused is readable from the moment the run works.
    run.standing_work_outcome = Some(outcome.clone());
    crate::graduation::save_run(app, run)?;
    report_standing_work(app, run, &outcome);
    Ok(())
}

/// GRD-FR-KDWA: what the standing-work step did, in the run's own log.
///
/// A step that wrote nothing reports nothing: a run whose stream was clean did
/// not act on it, and a record saying so would stand in every run's log. The
/// write is not guarded here — the dispatch record that follows it is, so a log
/// stream that cannot be written stops the run one record later rather than in
/// two places (GRD-FR-IKVE).
fn report_standing_work<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    outcome: &crate::graduation::StandingWorkOutcome,
) {
    if outcome.commit.is_none() && outcome.pushed.is_none() {
        return;
    }
    // The queue wait is the phase this happens in: the run is dispatched after
    // it, and no turn has started.
    let mut event = StructuredEvent::new(GraduationLogProducer::QueueWait, "standing work settled")
        .with("choice", run.standing_work.as_str())
        .with("committed", outcome.commit.is_some());
    if let Some(pushed) = outcome.pushed {
        event = event.with("pushed", pushed);
    }
    if let Some(failure) = outcome.push_failure.as_ref() {
        event = event.with("push_failure", failure.code.clone());
    }
    let _ = logs::emit(app, run, event);
}

/// What the repository's own ignore rules kept out of the change set.
///
/// The change set is what the application computed by walking the tree under
/// those rules, so a file the turn wrote that one of them hides is absent from
/// it: nobody reviews it and no commit writes it. Naming what was kept out is
/// what lets a reader decide which of it is authored work rather than build
/// output — a decision no rule can make.
///
/// An ignored directory is reported as one entry rather than walked, so a
/// dependency tree costs one line instead of forty thousand.
pub(super) fn hidden_paths(worktree: &PathBuf, run: &GraduationRun) -> (Vec<String>, u32) {
    /// How many the input carries. The rest are counted rather than named.
    const BOUND: usize = 200;

    let Some(base) = run.base_commit.as_deref() else {
        return (Vec::new(), 0);
    };
    let Ok(repo) = git2::Repository::open(worktree) else {
        return (Vec::new(), 0);
    };
    let Ok(oid) = git2::Oid::from_str(base) else {
        return (Vec::new(), 0);
    };
    let Ok(tree) = repo.find_commit(oid).and_then(|c| c.tree()) else {
        return (Vec::new(), 0);
    };
    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(true)
        .recurse_ignored_dirs(false);
    let Ok(diff) = repo.diff_tree_to_workdir_with_index(Some(&tree), Some(&mut opts)) else {
        return (Vec::new(), 0);
    };
    let mut paths: Vec<String> = Vec::new();
    for delta in diff.deltas() {
        if delta.status() != git2::Delta::Ignored {
            continue;
        }
        if let Some(path) = delta.new_file().path() {
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    // GRL-FR-DCKG, OPU-FR-WINO: the check folder and the scratch folder are
    // not authored work, so they are not named.
    paths.retain(|path| !super::checks_folder::is_check_path(path) && !is_scratch(path));
    paths.sort();
    paths.dedup();
    let omitted = paths.len().saturating_sub(BOUND) as u32;
    paths.truncate(BOUND);
    (paths, omitted)
}

/// GXD-FR-LBYG: what the working copy holds against the base commit.
pub(super) fn changed_paths(worktree: &PathBuf, run: &GraduationRun) -> Vec<String> {
    let Some(base) = run.base_commit.as_deref() else {
        return Vec::new();
    };
    let Ok(repo) = git2::Repository::open(worktree) else {
        return Vec::new();
    };
    let Ok(oid) = git2::Oid::from_str(base) else {
        return Vec::new();
    };
    let Ok(tree) = repo.find_commit(oid).and_then(|c| c.tree()) else {
        return Vec::new();
    };
    let mut opts = git2::DiffOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let Ok(diff) = repo.diff_tree_to_workdir_with_index(Some(&tree), Some(&mut opts)) else {
        return Vec::new();
    };
    let mut paths: Vec<String> = Vec::new();
    for delta in diff.deltas() {
        for file in [delta.new_file(), delta.old_file()] {
            if let Some(path) = file.path() {
                paths.push(path.to_string_lossy().into_owned());
            }
        }
    }
    // GRL-FR-DCKG, OPU-FR-WINO: neither folder is ever part of the change set.
    paths.retain(|path| !super::checks_folder::is_check_path(path) && !is_scratch(path));
    paths.sort();
    paths.dedup();
    paths
}

/// OPU-FR-WINO: whether a path is the scratch folder of a plan update.
fn is_scratch(path: &str) -> bool {
    crate::graduation::plan_updates::scratch::is_scratch_path(path)
}

/// The working copy the run's stream owns.
pub(super) fn stream_worktree<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<PathBuf> {
    crate::graduation::target_worktree(app, run)
}

/// GRL-FR-ISIL: why this turn is running.
pub(super) fn purpose_for(run: &GraduationRun) -> &'static str {
    // OPU-FR-WPSR, OPU-FR-TZBD, OPU-FR-VKBO: the turn that Continue from a
    // plan rest dispatches names its own purpose.
    if let Some(next) = run.checkpoint.plan.next_turn.as_ref() {
        if next.purpose == task_input::PURPOSE_ESCALATION_ANSWER {
            return task_input::PURPOSE_ESCALATION_ANSWER;
        }
        return task_input::PURPOSE_RESUME;
    }
    if !run.checkpoint.pending_escalation_answers.is_empty() {
        task_input::PURPOSE_ESCALATION_ANSWER
    } else if run.checkpoint.loop_instruction.is_some() {
        task_input::PURPOSE_REVISE
    } else if run.work_turns > 0 {
        task_input::PURPOSE_RESUME
    } else {
        task_input::PURPOSE_GENERATE
    }
}

/// GXD-FR-XPUR: the vendor session a resumed turn continues.
pub(super) fn resume_for(run: &GraduationRun, part: &str) -> Option<SessionRef> {
    if part != phases::PART_WORK {
        return None;
    }
    let resume = run.checkpoint.resume.as_ref()?;
    let session_id = resume.session_id.clone()?;
    Some(SessionRef {
        session_id: Some(session_id),
        continuation_token: resume.continuation_token.clone(),
        vendor: resume.vendor.clone(),
    })
}

/// GRL-FR-VIAT: the verdict a review turn answered with.
pub(super) fn read_verdict(execution: &AgentExecution) -> Option<ReviewVerdict> {
    let result = execution.response.as_ref()?.result.as_ref()?;
    let verdict: ReviewVerdict =
        serde_json::from_value(serde_json::Value::Object(result.clone())).ok()?;
    if verdict.rationale.trim().is_empty() {
        return None;
    }
    match verdict.verdict {
        // GRL-FR-VIAT: `ready` carries no finding; `revise` carries at least one.
        ReviewOutcome::Ready if !verdict.findings.is_empty() => None,
        ReviewOutcome::Revise if verdict.findings.is_empty() => None,
        _ => Some(verdict),
    }
}

/// GRL-FR-FRNJ / GRL-FR-ECES: the run summary a `ready` verdict carries, read
/// on its own after the verdict.
///
/// A summary that is absent, blank in a field, or of another shape is dropped.
/// The verdict, its correction count and the run's next step do not change. A
/// `revise` verdict carries no summary.
pub(super) fn read_run_summary<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    verdict: &ReviewVerdict,
    execution: &AgentExecution,
) -> Option<crate::graduation::RunSummary> {
    if verdict.verdict != ReviewOutcome::Ready {
        return None;
    }
    let raw = execution.response.as_ref()?.result.as_ref()?.get("summary")?;
    let summary = crate::graduation::RunSummary::read(raw);
    if summary.is_none() {
        logging::log_info(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation dropped a run summary it could not read",
            log_fields! { "run_id" => run.id.clone() },
        );
    }
    summary
}

/// GRL-FR-GQAB: the findings, in the order the review returned them.
pub(crate) fn compose_instruction(verdict: &ReviewVerdict) -> String {
    let mut out = String::from("The review asked for these changes.\n");
    for (index, finding) in verdict.findings.iter().enumerate() {
        out.push_str(&format!(
            "\n{}. [{}] {}\n   Correction: {}\n",
            index + 1,
            finding.severity.as_str(),
            finding.description,
            finding.correction
        ));
        if !finding.affected_files.is_empty() {
            out.push_str(&format!("   Files: {}\n", finding.affected_files.join(", ")));
        }
    }
    out
}

/// GRD-FR-PQMX: the message of the commit a `ready` verdict makes, and the
/// message an abandoned-turn commit is rewritten to (GRD-FR-WQTN).
///
/// A direct run commits under its own name alone, and an apply run under the
/// message of OCR-FR-UZNC. Every other run commits under the first line of its
/// prompt, with the change named in the body.
pub(super) fn graduation_message(run: &GraduationRun) -> String {
    const FALLBACK: &str = "Implementation run";
    // OCR-FR-UZNC: one line, with no body.
    if let Some(data) = run.openspec.as_ref().filter(|_| run.is_change_apply()) {
        return format!("Apply OpenSpec change {}", data.change);
    }
    if run.is_direct() {
        // A control character, a line break above all, would open a body.
        let name: String =
            run.input.draft_name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let name = name.trim();
        return if name.is_empty() { FALLBACK } else { name }.to_string();
    }
    let title = first_line(&run.input.prompt);
    let title = if title.is_empty() { FALLBACK.to_string() } else { title };
    format!("{title}\n\nImplemented from the change \"{}\".", run.input.draft_name)
}

pub(super) fn first_line(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("Implementation run");
    let line = line.trim_start_matches('#').trim();
    line.chars().take(72).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // GXD-FR-TJRV, GXD-FR-ELUF: which stops resume a review in place. A launch
    // failure and an abandoned review resume there too, but they are not stops
    // a command makes, so `stops_in_place` stays narrow.
    #[test]
    fn a_review_resumes_in_place_after_a_command_stop_a_launch_failure_or_an_abandon() {
        use GraduationInterruptionReason as R;
        // An exhaustive match, so a new reason cannot be added without a
        // decision here.
        let expected = |reason: R| match reason {
            R::AuthorPause | R::ApplicationShutdown | R::ProjectChanged => (true, true),
            R::LaunchFailed | R::ExecutionAbandoned => (false, true),
            R::RetryableFailure
            | R::LogPersistenceFailed
            | R::ExecutionTimeout
            | R::AgentExited
            | R::AgentTerminated
            | R::UnreadableAnswer
            | R::ExchangeFailed => (false, false),
        };
        for reason in [
            R::AuthorPause,
            R::ApplicationShutdown,
            R::ProjectChanged,
            R::LaunchFailed,
            R::ExecutionAbandoned,
            R::RetryableFailure,
            R::LogPersistenceFailed,
            R::ExecutionTimeout,
            R::AgentExited,
            R::AgentTerminated,
            R::UnreadableAnswer,
            R::ExchangeFailed,
        ] {
            let (in_place, review) = expected(reason);
            assert_eq!(stops_in_place(reason), in_place, "{reason:?} stops in place");
            assert_eq!(review_resumes_in_place(reason), review, "{reason:?} resumes the review");
        }
    }

    // GRD-FR-SWOJ, GRD-FR-WQTN, PVC-FR-ZQRE: a new abandoned turn uses the word
    // "implementation". The rewrite also finds the title of an older build, so
    // a run that an older build stopped completes on its own commit.
    #[test]
    fn the_abandoned_title_says_implementation_and_the_legacy_title_still_matches() {
        assert_eq!(ABANDONED_TITLE, "Abandoned implementation turn");
        assert!(ABANDONED_TITLES.contains(&ABANDONED_TITLE));
        assert!(ABANDONED_TITLES.contains(&"Abandoned graduation turn"));
    }
}
