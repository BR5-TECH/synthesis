//! The result of an ACP turn (EAP-FR-FKAI, EAP-FR-GIDX, EAP-FR-YVOA,
//! EAP-FR-ELSH, EAC-FR-YOEL).

use std::time::Instant;

use serde_json::Value;

use super::super::connected::stop::StopCause;
use super::super::connected::{read_answer, retryable_failure};
use super::super::protocol::{self, EnvelopeInvalid, ResultContract, SessionRef};
use super::super::{ProcessOutcome, TurnReport};

/// The code of a transport failure after the first prompt (EAP-FR-ELSH).
pub(super) const CONNECTION_LOST: &str = "connection_lost";

/// The JSON-RPC error code ACP gives `auth_required`.
pub(super) const AUTH_REQUIRED_CODE: i64 = -32000;

/// How the last prompt ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PromptEnd {
    /// The prompt returned this `stopReason`.
    Returned(String),
    /// The agent answered the prompt with a JSON-RPC error. The text is the
    /// agent's own, masked later.
    Refused(String),
    /// The transport failed after the prompt began.
    Lost,
    /// The turn stopped, and the prompt did not return in the grace.
    Stopped,
}

/// What the result is built from.
pub(super) struct TurnEnd {
    pub prompt: PromptEnd,
    pub stop: Option<StopCause>,
    pub answer: String,
    pub answer_truncated: bool,
    pub session: Option<SessionRef>,
    pub contract: Option<ResultContract>,
    pub started: Instant,
}

/// EAP-FR-YVOA: the session of every result.
pub(super) fn session_ref(session_id: &str, backend_id: &str) -> Option<SessionRef> {
    let session = SessionRef {
        session_id: Some(session_id.to_string()),
        continuation_token: None,
        vendor: Some(vendor_of(backend_id)),
    }
    .sanitized();
    (!session.is_empty()).then_some(session)
}

/// EAP-FR-YVOA: the vendor of a backend's sessions.
pub(super) fn vendor_of(backend_id: &str) -> String {
    format!("acp:{backend_id}")
}

/// The result of a turn that ended.
pub(super) fn report(end: TurnEnd, secrets: &[&str]) -> TurnReport {
    let base = TurnReport {
        session: end.session.clone(),
        ..TurnReport::ended(ProcessOutcome::Terminated, end.started)
    };
    let with = |process_outcome: ProcessOutcome| TurnReport { process_outcome, ..base.clone() };
    let stopped = |cause: Option<StopCause>| match cause {
        Some(StopCause::TimedOut) => with(ProcessOutcome::Timeout),
        Some(StopCause::Cancelled) | Some(StopCause::DurableFailed) => {
            with(ProcessOutcome::Cancelled)
        }
        None => with(ProcessOutcome::Terminated),
    };
    let failed = |code: &str| TurnReport {
        response: Some(retryable_failure(code)),
        ..with(ProcessOutcome::Completed)
    };
    let non_zero = |message: &str| TurnReport {
        agent_failure: protocol::vendor_failure_line(message, secrets),
        ..with(ProcessOutcome::NonZeroExit)
    };
    match end.prompt {
        PromptEnd::Stopped => stopped(end.stop),
        // A stop that the agent answered by ending the prompt is still the
        // stop's own outcome (EAP-FR-BTUF).
        _ if end.stop.is_some() => stopped(end.stop),
        PromptEnd::Lost => failed(CONNECTION_LOST),
        PromptEnd::Refused(message) => non_zero(&message),
        PromptEnd::Returned(reason) => match reason.as_str() {
            "end_turn" => {
                if end.answer_truncated {
                    return TurnReport {
                        refusal: Some(EnvelopeInvalid::OutputTruncated),
                        ..with(ProcessOutcome::InvalidStructuredOutput)
                    };
                }
                match read_answer(&end.answer, end.contract) {
                    Ok(envelope) => {
                        TurnReport { response: Some(envelope), ..with(ProcessOutcome::Completed) }
                    }
                    Err(reason) => TurnReport {
                        refusal: Some(reason),
                        ..with(ProcessOutcome::InvalidStructuredOutput)
                    },
                }
            }
            // The agent ended the prompt as cancelled, and the executor did
            // not ask for it.
            "cancelled" => with(ProcessOutcome::Terminated),
            "refusal" => non_zero("the agent refused the prompt"),
            "max_tokens" | "max_turn_requests" => failed(&reason),
            _ => non_zero("the agent ended the prompt with an unknown stop reason"),
        },
    }
}

/// The `stopReason` of a `session/prompt` result.
pub(super) fn stop_reason(result: &Value) -> String {
    result.get("stopReason").and_then(Value::as_str).unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(prompt: PromptEnd, answer: &str) -> TurnEnd {
        TurnEnd {
            prompt,
            stop: None,
            answer: answer.to_string(),
            answer_truncated: false,
            session: session_ref("s-1", "b1"),
            contract: None,
            started: Instant::now(),
        }
    }

    const ENVELOPE: &str =
        r#"{"protocol_version":1,"outcome":"success","summary":"done","result":{}}"#;

    // EAP-FR-GIDX, EAP-FR-FKAI, EAP-FR-YVOA: `end_turn` reads the answer as
    // the envelope, and the result carries the ACP session with no code.
    #[test]
    fn end_turn_reads_the_answer_as_the_envelope() {
        let done = report(end(PromptEnd::Returned("end_turn".into()), ENVELOPE), &[]);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        assert_eq!(done.response.unwrap().summary, "done");
        assert_eq!(done.exit_code, None);
        let session = done.session.unwrap();
        assert_eq!(session.session_id.as_deref(), Some("s-1"));
        assert_eq!(session.continuation_token, None);
        assert_eq!(session.vendor.as_deref(), Some("acp:b1"));
        // A fenced answer is read as its body.
        let fenced = format!("```json\n{ENVELOPE}\n```");
        let done = report(end(PromptEnd::Returned("end_turn".into()), &fenced), &[]);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        // Narration before the document is not part of it.
        let narrated = format!("I fixed it.\n<<<milestone: done 1>>>\n{ENVELOPE}");
        let done = report(end(PromptEnd::Returned("end_turn".into()), &narrated), &[]);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        let prose = report(end(PromptEnd::Returned("end_turn".into()), "I did it."), &[]);
        assert_eq!(prose.process_outcome, ProcessOutcome::InvalidStructuredOutput);
        assert_eq!(prose.refusal, Some(EnvelopeInvalid::Malformed));
    }

    // EAP-FR-GIDX, EAP-FR-ELSH: the other stop reasons, and a lost
    // connection.
    #[test]
    fn each_stop_reason_gives_its_outcome() {
        let refused = report(end(PromptEnd::Returned("refusal".into()), ""), &[]);
        assert_eq!(refused.process_outcome, ProcessOutcome::NonZeroExit);
        assert!(refused.agent_failure.is_some());
        for reason in ["max_tokens", "max_turn_requests"] {
            let done = report(end(PromptEnd::Returned(reason.into()), ""), &[]);
            assert_eq!(done.process_outcome, ProcessOutcome::Completed);
            let failure = done.response.unwrap().failure.unwrap();
            assert_eq!(failure.code, reason);
            assert!(failure.retryable);
        }
        let lost = report(end(PromptEnd::Lost, ""), &[]);
        assert_eq!(lost.response.unwrap().failure.unwrap().code, CONNECTION_LOST);
        let unasked = report(end(PromptEnd::Returned("cancelled".into()), ""), &[]);
        assert_eq!(unasked.process_outcome, ProcessOutcome::Terminated);
        let mut asked = end(PromptEnd::Returned("cancelled".into()), "");
        asked.stop = Some(StopCause::Cancelled);
        assert_eq!(report(asked, &[]).process_outcome, ProcessOutcome::Cancelled);
        let mut late = end(PromptEnd::Stopped, "");
        late.stop = Some(StopCause::TimedOut);
        assert_eq!(report(late, &[]).process_outcome, ProcessOutcome::Timeout);
    }
}
