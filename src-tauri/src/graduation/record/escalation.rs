//! The escalation of a run (`GXD-graduation-execution.md` GXD-FR-HGSU).

use super::*;

// ---------------------------------------------------------------------------
// Escalation (GXD-FR-HGSU)
// ---------------------------------------------------------------------------

/// One response an agent proposed for a question it asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationProposedResponse {
    /// The value submitted when this response is chosen.
    pub answer: String,
    /// One sentence, at most 5 words; submitted with the answer.
    pub summary: String,
    /// Display-only; at most 2 sentences and 12 words in total.
    pub description: String,
    /// ESU-FR-ZHYT: display-only; the answer that the agent would choose.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recommended: bool,
}

/// ESU-FR-ZHYT: where more than one response of a question is recommended, none
/// of them counts.
pub fn one_recommendation(
    mut options: Vec<GraduationProposedResponse>,
) -> Vec<GraduationProposedResponse> {
    if options.iter().filter(|o| o.recommended).count() > 1 {
        options.iter_mut().for_each(|o| o.recommended = false);
    }
    options
}

/// ESU-FR-16, EAC-FR-36: the questions as the agent gave them, numbered.
pub fn questions_from_agent(
    asked: &[crate::implementation_agents::protocol::AgentEscalationQuestion],
) -> Vec<GraduationEscalationQuestion> {
    let numbered = asked.iter().enumerate();
    numbered
        .map(|(index, question)| GraduationEscalationQuestion {
            position: index as u32 + 1,
            question: question.question.clone(),
            options: one_recommendation(
                question
                    .options
                    .iter()
                    .map(|option| GraduationProposedResponse {
                        answer: option.answer.clone(),
                        summary: option.summary.clone(),
                        description: option.description.clone(),
                        recommended: option.recommended,
                    })
                    .collect(),
            ),
        })
        .collect()
}

/// GXD-FR-HGSU: one recorded question, at the **stable position** the
/// application assigned it.
///
/// The position is what every later act names. A question's text is never an
/// identifier: two questions may read alike, and an answer matched by text
/// would attach to whichever question happened to match first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationEscalationQuestion {
    /// 1-based, stable, assigned in the order the questions arrived.
    pub position: u32,
    pub question: String,
    /// 0 to 3; empty where no fixed response suits.
    #[serde(default)]
    pub options: Vec<GraduationProposedResponse>,
}

/// GXD-FR-XPUR: which turn an answered escalation is delivered into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraduationEscalationOrigin {
    /// A work turn asked, and the answers continue that same turn.
    Work,
    /// A review turn asked, and the answers go to a fresh review turn.
    Review,
    /// A semantic merge turn asked, and the answers go to a fresh merge turn of
    /// the same attempt. Its questions reach the author unjudged: what such a
    /// turn asks is which of two contradictory requirements stands, and the
    /// contradiction is itself the evidence that nothing settles it.
    SemanticMerge,
}

impl GraduationEscalationOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Review => "review",
            Self::SemanticMerge => "semantic_merge",
        }
    }
}

/// One answer the author gave, at the position of the question it answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationEscalationAnswer {
    pub position: u32,
    pub answer: String,
    pub summary: String,
    /// GXD-FR-BJYT: the author's optional note beside a chosen response. A
    /// blank note is stored as no note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl GraduationEscalationAnswer {
    /// GXD-FR-BJYT: the same answer with a blank note removed and a note
    /// with text trimmed.
    pub fn normalized(mut self) -> Self {
        self.note = self.note.map(|note| note.trim().to_string()).filter(|note| !note.is_empty());
        self
    }
}

/// GXD-FR-HGSU: what a run in `awaiting_author` is waiting for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationEscalation {
    /// The agent's own reason, whole.
    pub reason: String,
    /// One to eight, in the order they arrived.
    pub questions: Vec<GraduationEscalationQuestion>,
    /// Which turn the answers are delivered into.
    pub origin: GraduationEscalationOrigin,
    /// RFC 3339 UTC.
    pub raised_at: String,
    /// The vendor session to resume, where the origin's turn can be resumed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<GraduationResumeRef>,
    /// ESU-FR-KQQR: the route that raised it. A record of an earlier version
    /// holds none and reads as `envelope`.
    #[serde(default)]
    pub route: GraduationEscalationRoute,
    /// GXD-FR-QPXW: RFC 3339 UTC, while a tool-form call waits for the author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_until: Option<String>,
}

/// GXD-FR-XPUR: the vendor session an answered escalation continues.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationResumeRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation_token: Option<String>,
    /// GXD-FR-GBBC / EAC-FR-WLOC: the vendor the executor reported for the
    /// session, carried back unchanged. `None` in a record written before the
    /// field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
}
