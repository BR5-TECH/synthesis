//! The result of an ACP turn (EAP-FR-FKAI, EAP-FR-GIDX, EAP-FR-YVOA,
//! EAP-FR-ELSH, EAC-FR-YOEL).

use std::time::Instant;

use serde_json::Value;

use super::super::protocol::{
    self, AgentFailure, AgentOutcome, AgentResponseEnvelope, EnvelopeInvalid, ResultContract,
    SessionRef,
};
use super::super::runtime::CapturedStream;
use super::super::{AgentExecution, ProcessOutcome};
use super::stop::StopCause;
use crate::tools::agent_exec::descriptor::codex::strip_optional_nulls;

/// The code of a transport failure after the first prompt (EAP-FR-ELSH).
pub(super) const CONNECTION_LOST: &str = "connection_lost";

/// EAP-FR-AUNE: the `vendor_failure` of a session the agent refuses for
/// authentication.
pub(in crate::tools::agent_exec) const AUTH_REQUIRED_FAILURE: &str =
    "the agent asks for authentication that the backend does not supply";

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
    pub stderr: CapturedStream,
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

/// EAP-FR-GIDX, EAP-FR-ELSH: the retryable `failed` result with `code`. It
/// is a completed turn with a failure envelope that the executor writes.
pub(in crate::tools::agent_exec) fn retryable_failure(code: &str) -> AgentResponseEnvelope {
    AgentResponseEnvelope {
        protocol_version: protocol::PROTOCOL_VERSION,
        outcome: AgentOutcome::Failure,
        summary: format!("The agent stopped before it answered: {code}."),
        result: None,
        failure: Some(AgentFailure {
            code: code.to_string(),
            message: format!("The protocol agent turn ended with {code}. Run the turn again."),
            retryable: true,
        }),
        escalation: None,
        session: None,
        metadata: None,
    }
}

/// EAP-FR-FKAI: the envelope read from the answer, on the terms of the Codex
/// response source.
///
/// The agent's text can hold narration and milestone lines before the
/// document. Where the whole text is not one document, the last line that
/// opens a document or a code fence starts the envelope.
pub(in crate::tools::agent_exec) fn read_answer(
    answer: &str,
    contract: Option<ResultContract>,
) -> Result<AgentResponseEnvelope, EnvelopeInvalid> {
    let decode = |text: &str| {
        let text = strip_fence(text.trim());
        match contract {
            Some(contract) => protocol::decode_envelope(&strip_optional_nulls(text, contract)),
            None => protocol::decode_envelope(text),
        }
    };
    let whole = decode(answer);
    if whole.is_ok() {
        return whole;
    }
    let starts = answer.match_indices('\n').map(|(at, _)| at + 1);
    let opening = starts
        .filter(|&at| answer[at..].starts_with('{') || answer[at..].starts_with("```"))
        .collect::<Vec<_>>();
    match opening.last() {
        Some(&at) => decode(&answer[at..]),
        None => whole,
    }
}

/// An answer in one Markdown code fence is read as the fence's body.
fn strip_fence(answer: &str) -> &str {
    let Some(body) = answer.strip_prefix("```") else { return answer };
    let Some(body) = body.strip_suffix("```") else { return answer };
    match body.find('\n') {
        Some(end) if body[..end].trim().chars().all(|c| c.is_ascii_alphanumeric()) => {
            body[end + 1..].trim()
        }
        _ => answer,
    }
}

/// The result of a turn that ended.
pub(super) fn execution(end: TurnEnd, vendor_failure_secrets: &[&str]) -> AgentExecution {
    let base = AgentExecution {
        process_outcome: ProcessOutcome::Terminated,
        exit_code: None,
        response: None,
        stdout: CapturedStream {
            bytes: end.answer.clone().into_bytes(),
            truncated: end.answer_truncated,
        },
        stderr: end.stderr.clone(),
        duration_ms: end.started.elapsed().as_millis() as u64,
        resume_unavailable: false,
        session: end.session.clone(),
        refusal: None,
        vendor_failure: None,
        container_removed: true,
    };
    let with = |process_outcome: ProcessOutcome| AgentExecution { process_outcome, ..base.clone() };
    let stopped = |cause: Option<StopCause>| match cause {
        Some(StopCause::TimedOut) => with(ProcessOutcome::Timeout),
        Some(StopCause::Cancelled) | Some(StopCause::DurableFailed) => {
            with(ProcessOutcome::Cancelled)
        }
        None => with(ProcessOutcome::Terminated),
    };
    let failed = |code: &str| AgentExecution {
        response: Some(retryable_failure(code)),
        ..with(ProcessOutcome::Completed)
    };
    let non_zero = |message: &str| AgentExecution {
        vendor_failure: protocol::vendor_failure_line(message, vendor_failure_secrets),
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
                    return AgentExecution {
                        refusal: Some(EnvelopeInvalid::OutputTruncated),
                        ..with(ProcessOutcome::InvalidStructuredOutput)
                    };
                }
                match read_answer(&end.answer, end.contract) {
                    Ok(envelope) => AgentExecution {
                        response: Some(envelope),
                        ..with(ProcessOutcome::Completed)
                    },
                    Err(reason) => AgentExecution {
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
            stderr: CapturedStream::default(),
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
        let done = execution(end(PromptEnd::Returned("end_turn".into()), ENVELOPE), &[]);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        assert_eq!(done.response.unwrap().summary, "done");
        assert_eq!(done.exit_code, None);
        let session = done.session.unwrap();
        assert_eq!(session.session_id.as_deref(), Some("s-1"));
        assert_eq!(session.continuation_token, None);
        assert_eq!(session.vendor.as_deref(), Some("acp:b1"));
        // A fenced answer is read as its body.
        let fenced = format!("```json\n{ENVELOPE}\n```");
        let done = execution(end(PromptEnd::Returned("end_turn".into()), &fenced), &[]);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        // Narration before the document is not part of it.
        let narrated = format!("I fixed it.\n<<<milestone: done 1>>>\n{ENVELOPE}");
        let done = execution(end(PromptEnd::Returned("end_turn".into()), &narrated), &[]);
        assert_eq!(done.process_outcome, ProcessOutcome::Completed);
        let prose = execution(end(PromptEnd::Returned("end_turn".into()), "I did it."), &[]);
        assert_eq!(prose.process_outcome, ProcessOutcome::InvalidStructuredOutput);
        assert_eq!(prose.refusal, Some(EnvelopeInvalid::Malformed));
    }

    // EAP-FR-GIDX, EAP-FR-ELSH: the other stop reasons, and a lost
    // connection.
    #[test]
    fn each_stop_reason_gives_its_outcome() {
        let refused = execution(end(PromptEnd::Returned("refusal".into()), ""), &[]);
        assert_eq!(refused.process_outcome, ProcessOutcome::NonZeroExit);
        assert!(refused.vendor_failure.is_some());
        for reason in ["max_tokens", "max_turn_requests"] {
            let done = execution(end(PromptEnd::Returned(reason.into()), ""), &[]);
            assert_eq!(done.process_outcome, ProcessOutcome::Completed);
            let failure = done.response.unwrap().failure.unwrap();
            assert_eq!(failure.code, reason);
            assert!(failure.retryable);
        }
        let lost = execution(end(PromptEnd::Lost, ""), &[]);
        assert_eq!(lost.response.unwrap().failure.unwrap().code, CONNECTION_LOST);
        let unasked = execution(end(PromptEnd::Returned("cancelled".into()), ""), &[]);
        assert_eq!(unasked.process_outcome, ProcessOutcome::Terminated);
        let mut asked = end(PromptEnd::Returned("cancelled".into()), "");
        asked.stop = Some(StopCause::Cancelled);
        assert_eq!(execution(asked, &[]).process_outcome, ProcessOutcome::Cancelled);
        let mut late = end(PromptEnd::Stopped, "");
        late.stop = Some(StopCause::TimedOut);
        assert_eq!(execution(late, &[]).process_outcome, ProcessOutcome::Timeout);
    }
}
