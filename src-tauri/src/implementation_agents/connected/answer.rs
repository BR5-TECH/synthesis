//! The answer of a connected agent, and the results that its adapter writes
//! itself (EAP-FR-FKAI, EAA-FR-FYWE, EAC-FR-YOEL).

use crate::implementation_agents::protocol::strict::strip_optional_nulls;
use crate::implementation_agents::protocol::{
    self, AgentFailure, AgentOutcome, AgentResponseEnvelope, EnvelopeInvalid, ResultContract,
};

/// EAP-FR-AUNE: the `agent_failure` of a session the agent refuses for
/// authentication.
pub(in crate::implementation_agents) const AUTH_REQUIRED_FAILURE: &str =
    "the agent asks for authentication that the backend does not supply";

/// EAP-FR-GIDX, EAP-FR-ELSH: the retryable `failed` result with `code`. It
/// is a completed turn with a failure envelope that the executor writes.
pub(in crate::implementation_agents) fn retryable_failure(code: &str) -> AgentResponseEnvelope {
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
pub(in crate::implementation_agents) fn read_answer(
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
