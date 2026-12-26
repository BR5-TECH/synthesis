//! Why a turn stopped, in the author's terms (`GRD-graduation.md`
//! GRD-FR-PUXO, `GXD-graduation-execution.md` GXD-FR-UZHX, GXD-FR-WJOW,
//! `GLG-graduation-loop-logging.md` GLG-FR-RLQZ).
//!
//! The executor knows how a turn ended: it timed out, it exited with a code, it
//! was terminated, or it answered in a shape nobody can read. This file keeps
//! that fact through to the run record, the detail the author reads, and the
//! structured log, so that a stopped run says what stopped it.

use super::*;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::implementation_agents::human_duration;

/// What the executor reported about a stopped turn. Counts and codes only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct StopFacts {
    pub process_outcome: Option<&'static str>,
    pub duration_ms: Option<u64>,
    pub limit_ms: Option<u64>,
    pub exit_code: Option<i32>,
    /// GLG-FR-RLQZ: why the answer was refused, where it was.
    pub refusal: Option<&'static str>,
}

/// One stop: the reason recorded on the run, the sentence the author reads,
/// and the facts the structured log carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stop {
    pub reason: GraduationInterruptionReason,
    pub detail: String,
    pub facts: StopFacts,
}

impl Stop {
    /// A stop with no executor facts: a pause, a shutdown, a project change, or
    /// a cancellation whose cause was not recorded.
    pub fn of_reason(reason: GraduationInterruptionReason) -> Self {
        Self { reason, detail: detail_of(reason).to_string(), facts: StopFacts::default() }
    }

    /// GLG-FR-RLQZ: a recorded stop that won over a turn which did return. The
    /// reason and the detail are the recorded stop's, and the log keeps the
    /// facts the executor reported about the turn.
    pub fn of_reason_with(reason: GraduationInterruptionReason, facts: StopFacts) -> Self {
        Self { facts, ..Self::of_reason(reason) }
    }
}

/// GLG-FR-RLQZ: the facts the executor reported about a turn that returned.
pub(super) fn facts_of(execution: &TurnReport, limit_ms: u64) -> StopFacts {
    StopFacts {
        process_outcome: Some(execution.process_outcome.as_str()),
        duration_ms: Some(execution.duration_ms),
        limit_ms: Some(limit_ms),
        exit_code: execution.exit_code,
        refusal: execution.refusal.as_ref().map(|r| r.as_str()),
    }
}

/// GXD-FR-UZHX / GXD-FR-WJOW: the stop a turn that ended on its own makes.
///
/// `None` for a turn that completed, which is not a stop. A turn the token
/// cancelled with no recorded cause is `retryable_failure`: the caller reads
/// the recorded cause first, so this is the fallback for that case alone.
pub(super) fn stop_of_execution(execution: &TurnReport, limit_ms: u64) -> Option<Stop> {
    let facts = facts_of(execution, limit_ms);
    // GXD-FR-WJOW: the vendor's own failure message where the result carries
    // one (EAC-FR-KBVA), which the executor masked.
    let vendor_report = execution
        .agent_failure
        .as_deref()
        .map(|message| format!(" The agent CLI reported: {message}"))
        .unwrap_or_default();
    let (reason, detail) = match execution.process_outcome {
        ProcessOutcome::Completed => return None,
        ProcessOutcome::Timeout => (
            GraduationInterruptionReason::ExecutionTimeout,
            format!(
                "The agent turn ran for {} and reached the stage time limit of {}, so the application stopped it.",
                human_duration(execution.duration_ms),
                human_duration(limit_ms)
            ),
        ),
        ProcessOutcome::NonZeroExit => (
            GraduationInterruptionReason::AgentExited,
            match execution.exit_code {
                Some(code) => format!(
                    "The agent process stopped with exit code {code} before it gave an answer.{vendor_report}"
                ),
                None => {
                    format!("The agent process stopped before it gave an answer.{vendor_report}")
                }
            },
        ),
        ProcessOutcome::Terminated => (
            GraduationInterruptionReason::AgentTerminated,
            format!(
                "The agent process was stopped from outside the application after {}.",
                human_duration(execution.duration_ms)
            ),
        ),
        ProcessOutcome::InvalidStructuredOutput => (
            GraduationInterruptionReason::UnreadableAnswer,
            match execution.refusal {
                // GXD-FR-WJOW: the fixed words of the refusal, and no agent
                // text. Then the vendor's own failure message.
                Some(refusal) => format!(
                    "The agent finished, but its answer was not in a shape this application can read: {}.{vendor_report}",
                    refusal.sentence(),
                ),
                None => format!(
                    "The agent finished, but its answer was not in a shape this application can read.{vendor_report}"
                ),
            },
        ),
        ProcessOutcome::Cancelled => (
            GraduationInterruptionReason::RetryableFailure,
            detail_of(GraduationInterruptionReason::RetryableFailure).to_string(),
        ),
    };
    Some(Stop { reason, detail, facts })
}

/// GXD-FR-UZHX / GXD-FR-WJOW: the stop of a turn that gave no report. The agent's
/// adapter wrote the sentence; the full error goes to the application log.
pub(super) fn stop_of_failure(failure: &TurnFailure, limit_ms: u64) -> Stop {
    Stop {
        reason: match failure.cause {
            FailureCause::NotStarted => GraduationInterruptionReason::LaunchFailed,
            FailureCause::MachineFailed => GraduationInterruptionReason::RemoteFailed,
            // GBX-FR-BFVX: an exchange failure after the turn has its own reason.
            FailureCause::WorkNotDelivered => GraduationInterruptionReason::ExchangeFailed,
            FailureCause::RecordNotKept(_) => GraduationInterruptionReason::LaunchFailed,
        },
        detail: failure.detail.clone(),
        facts: StopFacts { limit_ms: Some(limit_ms), ..StopFacts::default() },
    }
}

/// What the author is told about a stop that carries no executor facts.
pub(in crate::graduation) fn detail_of(reason: GraduationInterruptionReason) -> &'static str {
    match reason {
        GraduationInterruptionReason::AuthorPause => "You paused this run.",
        GraduationInterruptionReason::MaintainerRestart => {
            "The agent that watches the runs restarted this turn."
        }
        GraduationInterruptionReason::ExecutionAbandoned => {
            "The application stopped while this run was working."
        }
        GraduationInterruptionReason::ApplicationShutdown => {
            "The application closed while this run was working."
        }
        GraduationInterruptionReason::ProjectChanged => {
            "The project changed while this run was working."
        }
        GraduationInterruptionReason::LogPersistenceFailed => {
            "The run's log could not be written, so the turn was stopped."
        }
        _ => "The run was stopped before the turn finished.",
    }
}

/// GXD-FR-WJOW: the detail a stop rests the run with, once the turn's work is
/// settled. A turn that could not launch ran nothing, so its detail stays the
/// one sentence for its error kind.
pub(super) fn settled_detail(stop: &Stop, committed: Option<bool>) -> String {
    if matches!(
        stop.reason,
        GraduationInterruptionReason::LaunchFailed
            | GraduationInterruptionReason::ExchangeFailed
            | GraduationInterruptionReason::RemoteFailed
    ) {
        return stop.detail.clone();
    }
    format!("{} {}", stop.detail, committed_sentence(committed))
}

/// GXD-FR-WJOW: the sentence that says what became of the turn's work.
pub(super) fn committed_sentence(committed: Option<bool>) -> &'static str {
    match committed {
        Some(true) => "What the turn wrote is committed as an abandoned turn.",
        Some(false) => "The turn changed nothing, so nothing was committed.",
        None => "What the turn wrote is not committed.",
    }
}

/// GLG-FR-RLQZ: the one `run interrupted` record a stopped turn appends.
///
/// `false` means the record could not be stored, and the run already rests on
/// `log_persistence_failed` (GRD-FR-IKVE).
#[must_use]
pub(super) fn note_interrupted<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    stop: &Stop,
) -> bool {
    let level =
        if stop.reason.is_failure() { GraduationLogLevel::Error } else { GraduationLogLevel::Info };
    let mut event = StructuredEvent::new(GraduationLogProducer::StageTransition, "run interrupted")
        .at_level(level)
        .leaving(run.observability.current_stage)
        .with("reason", stop.reason.as_str());
    if let Some(outcome) = stop.facts.process_outcome {
        event = event.with("process_outcome", outcome);
    }
    if let Some(duration) = stop.facts.duration_ms {
        event = event.with("duration_ms", duration);
    }
    if let Some(limit) = stop.facts.limit_ms {
        event = event.with("limit_ms", limit);
    }
    if let Some(code) = stop.facts.exit_code {
        event = event.with("exit_code", code);
    }
    if let Some(refusal) = stop.facts.refusal {
        event = event.with("refusal", refusal);
    }
    logs::emit(app, run, event)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn execution(outcome: ProcessOutcome, exit_code: Option<i32>, duration_ms: u64) -> TurnReport {
        TurnReport {
            process_outcome: outcome,
            exit_code,
            response: None,
            usage: None,
            duration_ms,
            resume_unavailable: false,
            refusal: None,
            agent_failure: None,
            session: None,
            may_still_run: false,
        }
    }

    const TWO_HOURS: u64 = 2 * 60 * 60 * 1000;

    // GXD-FR-UZHX / GXD-FR-WJOW: a timed-out turn names the time it ran and
    // the limit it reached, and carries both into the log facts.
    #[test]
    fn a_timeout_names_the_elapsed_time_and_the_limit() {
        let stop = stop_of_execution(
            &execution(ProcessOutcome::Timeout, None, TWO_HOURS + 2_000),
            TWO_HOURS,
        )
        .expect("a timeout is a stop");
        assert_eq!(stop.reason, GraduationInterruptionReason::ExecutionTimeout);
        assert_eq!(
            stop.detail,
            "The agent turn ran for 2 h and reached the stage time limit of 2 h, so the application stopped it."
        );
        assert_eq!(stop.facts.process_outcome, Some("timeout"));
        assert_eq!(stop.facts.duration_ms, Some(TWO_HOURS + 2_000));
        assert_eq!(stop.facts.limit_ms, Some(TWO_HOURS));
        assert_eq!(stop.facts.exit_code, None);
    }

    // GXD-FR-UZHX / GXD-FR-WJOW: a non-zero exit names its exit code.
    #[test]
    fn a_non_zero_exit_names_the_exit_code() {
        let stop =
            stop_of_execution(&execution(ProcessOutcome::NonZeroExit, Some(137), 5_000), TWO_HOURS)
                .expect("an exit is a stop");
        assert_eq!(stop.reason, GraduationInterruptionReason::AgentExited);
        assert!(stop.detail.contains("exit code 137"), "{}", stop.detail);
        assert_eq!(stop.facts.exit_code, Some(137));
        assert_eq!(stop.facts.process_outcome, Some("non_zero_exit"));
    }

    // GXD-FR-WJOW / EAC-FR-KBVA: a non-zero exit ends with the vendor's
    // failure message where the result carries one.
    #[test]
    fn a_non_zero_exit_appends_the_vendor_failure() {
        let failed = TurnReport {
            agent_failure: Some("stream disconnected".to_string()),
            ..execution(ProcessOutcome::NonZeroExit, Some(1), 5_000)
        };
        let stop = stop_of_execution(&failed, TWO_HOURS).expect("a stop");
        assert_eq!(
            stop.detail,
            "The agent process stopped with exit code 1 before it gave an answer. The agent CLI reported: stream disconnected"
        );
        let no_code = TurnReport { exit_code: None, ..failed.clone() };
        let stop = stop_of_execution(&no_code, TWO_HOURS).expect("a stop");
        assert_eq!(
            stop.detail,
            "The agent process stopped before it gave an answer. The agent CLI reported: stream disconnected"
        );
    }

    // GXD-FR-UZHX: an exit with no code still names the cause.
    #[test]
    fn a_non_zero_exit_without_a_code_still_says_the_process_stopped() {
        let stop =
            stop_of_execution(&execution(ProcessOutcome::NonZeroExit, None, 5_000), TWO_HOURS)
                .expect("an exit is a stop");
        assert_eq!(stop.reason, GraduationInterruptionReason::AgentExited);
        assert_eq!(stop.detail, "The agent process stopped before it gave an answer.");
    }

    // GXD-FR-UZHX: termination and an unreadable answer each have their own reason.
    #[test]
    fn termination_and_an_unreadable_answer_have_their_own_reasons() {
        let terminated =
            stop_of_execution(&execution(ProcessOutcome::Terminated, None, 90_000), TWO_HOURS)
                .expect("a termination is a stop");
        assert_eq!(terminated.reason, GraduationInterruptionReason::AgentTerminated);
        assert!(terminated.detail.contains("after 1 min 30 s"), "{}", terminated.detail);
        let unreadable = stop_of_execution(
            &execution(ProcessOutcome::InvalidStructuredOutput, Some(0), 1_000),
            TWO_HOURS,
        )
        .expect("an unreadable answer is a stop");
        assert_eq!(unreadable.reason, GraduationInterruptionReason::UnreadableAnswer);
    }

    // GXD-FR-WJOW / EAC-FR-KBVA: an unreadable answer gives the fixed words
    // of its refusal, then the vendor's failure message where there is one.
    #[test]
    fn an_unreadable_answer_appends_the_vendor_failure() {
        use crate::implementation_agents::protocol::EnvelopeInvalid;
        let failed = TurnReport {
            refusal: Some(EnvelopeInvalid::VendorRunFailed),
            agent_failure: Some("usage limit reached".to_string()),
            ..execution(ProcessOutcome::InvalidStructuredOutput, Some(0), 1_000)
        };
        let stop = stop_of_execution(&failed, TWO_HOURS).expect("a stop");
        assert_eq!(
            stop.detail,
            format!(
                "The agent finished, but its answer was not in a shape this application can read: {}. The agent CLI reported: usage limit reached",
                EnvelopeInvalid::VendorRunFailed.sentence()
            )
        );

        let silent = TurnReport { agent_failure: None, ..failed };
        let stop = stop_of_execution(&silent, TWO_HOURS).expect("a stop");
        assert!(stop
            .detail
            .ends_with(&format!("{}.", EnvelopeInvalid::VendorRunFailed.sentence())));
    }

    // GRD-FR-PUXO: a cancellation with no recorded cause is the one stop that
    // stays `retryable_failure`; a completed turn is no stop at all.
    #[test]
    fn a_cancellation_without_a_cause_stays_retryable_and_a_completion_is_no_stop() {
        let cancelled =
            stop_of_execution(&execution(ProcessOutcome::Cancelled, None, 1_000), TWO_HOURS)
                .expect("a cancellation is a stop");
        assert_eq!(cancelled.reason, GraduationInterruptionReason::RetryableFailure);
        assert!(stop_of_execution(
            &execution(ProcessOutcome::Completed, Some(0), 1_000),
            TWO_HOURS
        )
        .is_none());
    }

    // GRD-FR-PUXO: a record written with `retryable_failure` still loads, and
    // every reason keeps the name the store and the frontend read.
    #[test]
    fn every_reason_round_trips_under_its_stored_name() {
        use GraduationInterruptionReason::*;
        let stored: crate::graduation::GraduationInterruption =
            serde_json::from_value(serde_json::json!({
                "reason": "retryable_failure",
                "at": "2026-10-03T22:02:36Z",
                "detail": "The run was stopped before the turn finished.",
                "streamReleased": true
            }))
            .expect("a stored record with the legacy reason loads");
        assert_eq!(stored.reason, RetryableFailure);
        for reason in [
            AuthorPause,
            ApplicationShutdown,
            ProjectChanged,
            RetryableFailure,
            LogPersistenceFailed,
            ExecutionAbandoned,
            ExecutionTimeout,
            AgentExited,
            AgentTerminated,
            UnreadableAnswer,
            LaunchFailed,
            RemoteFailed,
            ExchangeFailed,
            MaintainerRestart,
        ] {
            let value = serde_json::to_value(reason).expect("a reason serialises");
            assert_eq!(value, serde_json::json!(reason.as_str()));
            let back: GraduationInterruptionReason =
                serde_json::from_value(value).expect("a reason deserialises");
            assert_eq!(back, reason);
        }
    }

    // GRU-FR-BLSS / GLG-FR-RLQZ: only a pause, a shutdown and a project change
    // are stops the author or the application made on purpose.
    #[test]
    fn only_deliberate_stops_are_not_failures() {
        use GraduationInterruptionReason::*;
        for reason in [AuthorPause, ApplicationShutdown, ProjectChanged, MaintainerRestart] {
            assert!(!reason.is_failure(), "{reason:?}");
        }
        for reason in [
            RetryableFailure,
            LogPersistenceFailed,
            ExecutionAbandoned,
            ExecutionTimeout,
            AgentExited,
            AgentTerminated,
            UnreadableAnswer,
            LaunchFailed,
            RemoteFailed,
            ExchangeFailed,
        ] {
            assert!(reason.is_failure(), "{reason:?}");
        }
    }
}
