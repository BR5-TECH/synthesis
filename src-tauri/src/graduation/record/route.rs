//! The route an escalation reached the run by (`ESU-escalate-to-user-tool.md` ESU-FR-KQQR).

use serde::{Deserialize, Serialize};

/// ESU-FR-KQQR: the route an escalation reached the run by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraduationEscalationRoute {
    /// The `escalation_required` envelope of a turn (EAC-FR-36).
    #[default]
    Envelope,
    /// The `escalate_to_user` request of a Review result (ESU-FR-19).
    Result,
    /// A call of the served tool `escalate_to_user` (ESU-FR-PPLP).
    Tool,
}

impl GraduationEscalationRoute {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Envelope => "envelope",
            Self::Result => "result",
            Self::Tool => "tool",
        }
    }
}
