//! The results that the adapter of a connected agent writes itself (EAP-FR-GIDX, EAC-FR-YOEL).

use crate::implementation_agents::protocol::{
    self, AgentFailure, AgentOutcome, AgentResponseEnvelope,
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
