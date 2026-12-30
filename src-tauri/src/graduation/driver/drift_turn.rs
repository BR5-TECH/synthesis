//! One question to the agent of a drift run, and the answer that the application
//! can use (`../ai/GRL-graduation-loop.md` GRL-FR-ZWOV, GRL-FR-TQEM).
//!
//! An answer that the application refuses is asked for one more time: in the
//! session of the turn where the agent resumes it, and otherwise as the same
//! turn again in a new session. No rule here reads which agent it is: a session
//! that is not reported, or not honoured, is what says that it cannot resume.

use super::corrections::{self, correction_section, Corrected};
use super::dispatch::{execute, TurnRequest};
use super::drive::settings_for_dispatch;
use super::settings::TurnBound;
use super::stops::{self, Stop};
use super::turns::{cancellation_reason_of, discarded_meanwhile};
use super::*;
use crate::factory::drift::input::DriftTaskContext;
use crate::graduation::logs::{self, GraduationLogProducer, StructuredEvent};
use crate::implementation_agents::protocol::AgentOutcome;

/// The causes of a failed drift turn, beside the reasons of a stopped turn.
pub(crate) const FAIL_ESCALATED: &str = "drift_escalated";
pub(crate) const FAIL_AGENT_REPORTED: &str = "agent_reported_failure";

/// GRL-FR-ZWOV, GRL-FR-TQEM: the sections of `refusals.md` for the turn that
/// answers again: in its session, and in a new one.
pub const REFUSAL_DRIFT_ANSWER: &str = "drift_answer";
pub const REFUSAL_DRIFT_REPEAT: &str = "drift_repeat";

/// What one question gave.
pub(super) enum Asked<T> {
    Answer(T),
    /// The turn failed, with its typed cause. The run goes on or fails.
    Failed(String),
    /// The total time of the run is used.
    TimeSpent,
    /// The run already rests or ended, and nothing more is written.
    Rested,
}

/// What the application makes of one answer: what it can use of it, and each
/// problem.
pub(super) struct Read<T> {
    pub usable: Option<T>,
    pub problems: Vec<String>,
}

/// The question: where the turn stands, its part, and what it is told.
pub(super) struct Question<'a> {
    pub directory: &'a std::path::Path,
    pub part: &'static str,
    pub context: DriftTaskContext,
}

/// How a turn ended, before its answer is read.
enum Ended {
    Report(Box<TurnReport>),
    Failed(String),
    TimeSpent,
    Rested,
}

/// How the turn that answers again is asked.
enum Again {
    InSession(SessionRef),
    NewSession,
}

/// Ask one question of a drift run, and one more time where its answer is
/// refused.
pub(super) async fn ask<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    question: Question<'_>,
    read: impl Fn(&serde_json::Value) -> Read<T>,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) -> Asked<T> {
    let settings = settings_for_dispatch(app, run, question.part);
    if settings.remaining_total_ms(run.turn_time_used_ms) == 0 {
        return Asked::TimeSpent;
    }
    let input = task_input::compose_drift_input(run, question.part, question.context.clone());
    if input.validate(0).is_err() {
        return Asked::Failed("task_invalid".to_string());
    }
    if !note_turn(app, run, question.part, None) {
        return Asked::Rested;
    }
    let bound = settings.turn_bound(run.turn_time_used_ms);
    let turns = run.work_turns;
    let turn = TurnRequest {
        execution_directory: question.directory,
        part: question.part,
        input,
        bound,
        resume: None,
    };
    // GRL-FR-QKDC: an envelope that cannot be read is corrected in its session.
    let (outcome, bound) =
        match corrections::execute_with_correction(app, run, turn, cancellation, dispatch).await {
            Corrected::Settle(outcome, bound) => (*outcome, bound),
            // Only a merge run restarts its merge.
            Corrected::Stopped | Corrected::Restarted => return Asked::Rested,
        };
    let report = match ended(app, run, outcome, bound) {
        Ended::Report(report) => report,
        Ended::Failed(cause) => return Asked::Failed(cause),
        Ended::TimeSpent => return Asked::TimeSpent,
        Ended::Rested => return Asked::Rested,
    };
    let corrected = run.work_turns != turns;
    let session = session_of(&report);
    let first = match read_report(&report, &read) {
        Ok(first) => first,
        Err(cause) => return Asked::Failed(cause),
    };
    if first.problems.is_empty() {
        return last(first);
    }
    // GRL-FR-QKDC: a correction that ran in the session of the turn is the one
    // that the answer gets. A correction whose session was not honoured has no
    // session, and it counts for nothing.
    let again = match session {
        Some(_) if corrected => return last(first),
        Some(session) => Again::InSession(session),
        None => Again::NewSession,
    };
    again_until_read(app, run, &question, first, again, &read, cancellation, dispatch).await
}

/// GRL-FR-TQEM: ask again in the session, and in a new one where the agent did
/// not honour it.
#[allow(clippy::too_many_arguments)] // The question, its first answer, and the seams of a turn.
async fn again_until_read<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    question: &Question<'_>,
    mut held: Read<T>,
    mut again: Again,
    read: &impl Fn(&serde_json::Value) -> Read<T>,
    cancellation: &CancellationToken,
    dispatch: &dyn seams::GraduationDispatch<R>,
) -> Asked<T> {
    loop {
        let settings = settings_for_dispatch(app, run, question.part);
        // No time for a second answer: what the first one gave counts.
        if settings.remaining_total_ms(run.turn_time_used_ms) == 0 {
            return match held.usable {
                Some(usable) => Asked::Answer(usable),
                None => Asked::TimeSpent,
            };
        }
        let (section, resume) = match again {
            Again::InSession(session) => (REFUSAL_DRIFT_ANSWER, Some(session)),
            Again::NewSession => (REFUSAL_DRIFT_REPEAT, None),
        };
        let resumes = resume.is_some();
        let mut context = question.context.clone();
        context.problems.clone_from(&held.problems);
        let mut input = task_input::compose_drift_input(run, question.part, context);
        input.correction = prompts::prompt_section(&prompts::REFUSALS, section);
        logging::log_warn(
            app,
            &crate::logging::BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation asks a drift turn again because its answer was refused",
            log_fields! {
                "run_id" => run.id.clone(),
                "part" => question.part,
                "problems" => held.problems.len() as i64,
                "same_session" => resumes,
            },
        );
        if !note_turn(app, run, question.part, Some(section)) {
            return Asked::Rested;
        }
        let bound = settings.turn_bound(run.turn_time_used_ms);
        let turn = TurnRequest {
            execution_directory: question.directory,
            part: question.part,
            input,
            bound,
            resume,
        };
        let outcome = execute(app, run, turn, cancellation, dispatch).await;
        let not_honoured = outcome.as_ref().is_ok_and(|report| report.resume_unavailable);
        let report = match ended(app, run, outcome, bound) {
            Ended::Report(report) => report,
            Ended::Rested => return Asked::Rested,
            // The second turn did not answer, so what the first one gave counts.
            Ended::Failed(cause) if !not_honoured => {
                return held.usable.map_or(Asked::Failed(cause), Asked::Answer)
            }
            Ended::TimeSpent => return held.usable.map_or(Asked::TimeSpent, Asked::Answer),
            Ended::Failed(_) => {
                again = Again::NewSession;
                continue;
            }
        };
        if resumes && not_honoured {
            again = Again::NewSession;
            continue;
        }
        let second = match read_report(&report, read) {
            Ok(second) => second,
            Err(cause) => return held.usable.map_or(Asked::Failed(cause), Asked::Answer),
        };
        if second.usable.is_some() {
            held = second;
        }
        return last(held);
    }
}

/// The answer that counts, with what the application can use of it.
fn last<T>(read: Read<T>) -> Asked<T> {
    match read.usable {
        Some(usable) => Asked::Answer(usable),
        None => Asked::Failed(GraduationInterruptionReason::UnreadableAnswer.as_str().to_string()),
    }
}

/// Count one turn, and record its start in the log of the run.
fn note_turn<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    part: &str,
    refusal: Option<&str>,
) -> bool {
    run.work_turns += 1;
    let mut started = StructuredEvent::new(GraduationLogProducer::WorkTurn, "work turn started")
        .with("part", part)
        .with("turn", run.work_turns)
        .with("check_part", run.drift.as_ref().map(|data| data.part).unwrap_or_default())
        .with("corrected", refusal.is_some());
    if let Some(refusal) = refusal {
        started = started.with("refusal", refusal);
    }
    logs::emit(app, run, started)
}

/// The session that the turn can be continued in, where the agent reported one.
fn session_of(report: &TurnReport) -> Option<SessionRef> {
    if report.resume_unavailable {
        return None;
    }
    let reported = report.response.as_ref().and_then(|response| response.session.as_ref());
    let session = report.session.as_ref().or(reported)?;
    session.session_id.as_ref().filter(|id| !id.is_empty())?;
    Some(session.clone())
}

/// What a report says. An error is a turn that no second turn repairs.
fn read_report<T>(
    report: &TurnReport,
    read: &impl Fn(&serde_json::Value) -> Read<T>,
) -> Result<Read<T>, String> {
    if report.process_outcome == ProcessOutcome::InvalidStructuredOutput {
        let unreadable = GraduationInterruptionReason::UnreadableAnswer.as_str().to_string();
        let refusal = report.refusal.ok_or_else(|| unreadable.clone())?;
        correction_section(refusal.as_str()).ok_or(unreadable)?;
        return Ok(Read { usable: None, problems: vec![refusal.sentence().to_string()] });
    }
    let Some(response) = report.response.as_ref() else {
        return Err(GraduationInterruptionReason::UnreadableAnswer.as_str().to_string());
    };
    if response.escalation.is_some() {
        return Err(FAIL_ESCALATED.to_string());
    }
    if response.outcome != AgentOutcome::Success {
        return Err(FAIL_AGENT_REPORTED.to_string());
    }
    let result = response.result.clone().unwrap_or_default();
    Ok(read(&serde_json::Value::Object(result)))
}

/// What the end of a turn means for the run, before its answer is read. The
/// order is that of the turn of a PR summary run.
fn ended<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    outcome: Result<TurnReport, TurnFailure>,
    bound: TurnBound,
) -> Ended {
    // GRD-FR-EWTN: a run discarded while its turn ran takes nothing.
    if discarded_meanwhile(app, run) {
        return Ended::Rested;
    }
    if let Err(TurnFailure { cause: FailureCause::RecordNotKept(failure), .. }) = &outcome {
        logs::note_durable_failure(app, run, failure);
    }
    // GRD-FR-PDNY: a container that may still run rests the run, and it can
    // still write in the checkout, so the next dispatch makes a new one.
    if super::moved_on::container_left(&outcome) {
        super::drift_checkout::forget(&run.id);
        super::moved_on::rest_on_running_container(app, run, None);
        return Ended::Rested;
    }
    // GRD-FR-HRXA: a run that a later command moved on keeps its state.
    if super::moved_on::moved_on(app, run).is_some() {
        super::moved_on::record_commit_only(app, run, None);
        return Ended::Rested;
    }
    // GRD-FR-CCHK: a stop of the author or of the application rests the run,
    // whatever the turn answered.
    if let Some(reason) = cancellation_reason_of(app, &run.id) {
        let stop = match &outcome {
            Ok(report) => Stop::of_reason_with(reason, stops::facts_of(report, bound.limit_ms)),
            Err(_) => Stop::of_reason(reason),
        };
        rest(app, run, stop);
        return Ended::Rested;
    }
    match outcome {
        Ok(report) => match report.process_outcome {
            ProcessOutcome::Completed | ProcessOutcome::InvalidStructuredOutput => {
                Ended::Report(Box::new(report))
            }
            ProcessOutcome::Cancelled => {
                let facts = stops::facts_of(&report, bound.limit_ms);
                let reason = GraduationInterruptionReason::RetryableFailure;
                rest(app, run, Stop::of_reason_with(reason, facts));
                Ended::Rested
            }
            // GRL-FR-WZTE: the total time ended the turn, and not the turn itself.
            ProcessOutcome::Timeout if bound.total_governs => Ended::TimeSpent,
            _ => {
                let stop = stops::stop_of_execution(&report, bound.limit_ms);
                let reason = stop.map(|stop| stop.reason);
                let reason = reason.unwrap_or(GraduationInterruptionReason::RetryableFailure);
                Ended::Failed(reason.as_str().to_string())
            }
        },
        // GRD-FR-IKVE: a run whose log cannot be written rests, and Continue
        // tries the log first.
        Err(TurnFailure { cause: FailureCause::RecordNotKept(_), .. }) => {
            rest(app, run, Stop::of_reason(GraduationInterruptionReason::LogPersistenceFailed));
            Ended::Rested
        }
        Err(error) => {
            let mut fields = log_fields! {
                "run_id" => run.id.clone(),
                "kind" => error.code.as_str(),
            };
            if let Some(text) = &error.log_text {
                fields.insert("error".to_string(), text.clone().into());
            }
            logging::log_error(
                app,
                &crate::logging::BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not launch a turn of a drift run",
                fields,
            );
            Ended::Failed(stops::stop_of_failure(&error, bound.limit_ms).reason.as_str().into())
        }
    }
}

/// GRD-FR-DWAQ: rest the run `interrupted`, so Continue goes on with the part
/// that is not finished.
pub(super) fn rest<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    stop: Stop,
) {
    if !stops::note_interrupted(app, run, &stop) {
        return;
    }
    let _ = transitions::interrupt(app, run, stop.reason, stop.detail);
}
