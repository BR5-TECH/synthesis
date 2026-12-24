//! What the checkpoint holds of a turn's answer: one that is asked again
//! (GRL-FR-HWLD), and one that waits for Continue (GRD-FR-HWKB).

use super::*;
use crate::implementation_agents::protocol::{AgentResponseEnvelope, SessionRef};

/// GRL-FR-QKDC / GRL-FR-HWLD: one refused answer that is asked again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationAnswerCorrection {
    /// The part of the loop whose turn was refused: `work` or `review`.
    pub part: String,
    /// The closed refusal of `EAC-execute-agent-cli.md` EAC-FR-22.
    pub reason: String,
    /// The session the refused turn ran in.
    pub resume: GraduationResumeRef,
    /// GRL-FR-OFRC: what was wrong with the `prior_findings` of the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior_findings: Option<PriorFindingsRefusal>,
}

/// GRD-FR-HWKB: the answer of a completed work turn that rested the run on its
/// container. The first step after Continue settles it (GRD-FR-VTQS).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptAnswer {
    #[serde(default, with = "json_text", skip_serializing_if = "Option::is_none")]
    pub response: Option<AgentResponseEnvelope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionRef>,
    /// The Git tree of the working copy as the turn left it, for the check
    /// trees of GRL-FR-ICGH. `None` where it could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// GXD-FR-WWDL: the tool-form escalation that was open when the turn
    /// returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation: Option<GraduationEscalation>,
    /// GXD-FR-SDJY: the answers given after the wait of that escalation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub late_answers: Vec<GraduationEscalationAnswer>,
}

impl KeptAnswer {
    /// Whether the answer asks the author something, in either form.
    pub fn escalates(&self) -> bool {
        self.escalation.is_some() || self.response.as_ref().is_some_and(|r| r.escalation.is_some())
    }
}

/// The envelope as one JSON text. Its `result` can hold a `null`, such as the
/// exit status of a check that did not finish, and TOML has no `null`.
mod json_text {
    use super::AgentResponseEnvelope;
    use serde::{de, ser, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        response: &Option<AgentResponseEnvelope>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match response {
            Some(response) => serializer
                .serialize_some(&serde_json::to_string(response).map_err(ser::Error::custom)?),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<AgentResponseEnvelope>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .map(|text| serde_json::from_str(&text).map_err(de::Error::custom))
            .transpose()
    }
}
