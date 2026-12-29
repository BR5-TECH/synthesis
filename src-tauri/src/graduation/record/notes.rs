//! The agent notes and the follow-ups of a run
//! (`RNF-run-notes-and-follow-ups.md` RNF-FR-HEJN, RNF-FR-MJFJ, RNF-FR-HNES).

use serde::{Deserialize, Serialize};

/// NAT-FR-BXPS: the level of an agent note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentNoteLevel {
    Info,
    Warning,
}

impl AgentNoteLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
        }
    }
}

/// RNF-FR-SNBO: the state of an agent note.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentNoteState {
    #[default]
    New,
    Acknowledged,
}

/// RNF contract surface: one note of a run agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentNote {
    /// RNF-FR-HNES: `n1`, `n2`, …
    pub id: String,
    pub level: AgentNoteLevel,
    pub text: String,
    pub turn_kind: String,
    pub pass: u32,
    /// RFC 3339 UTC.
    pub at: String,
    #[serde(default)]
    pub state: AgentNoteState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_at: Option<String>,
    /// RNF-FR-YTJE: the task the author made from the note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "draftId")]
    pub task_id: Option<String>,
    /// RNF-FR-VCXB: the feature that the task belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "changeRequestFeatureId")]
    pub task_feature_id: Option<String>,
}

/// PFU-FR-LYAB: the kind of a follow-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpKind {
    Task,
    Defect,
}

impl FollowUpKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Defect => "defect",
        }
    }
}

/// RNF-FR-DWOT: the state of a follow-up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpState {
    #[default]
    Proposed,
    Accepted,
    Dismissed,
}

/// RNF contract surface: one follow-up that a run agent proposes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUp {
    /// RNF-FR-HNES: `f1`, `f2`, …
    pub id: String,
    pub kind: FollowUpKind,
    pub title: String,
    /// PFU-FR-TZKA: the task text.
    pub description: String,
    /// RNF-FR-KEUO: how many times an agent changed the text.
    #[serde(default)]
    pub revision: u32,
    pub reason: String,
    pub turn_kind: String,
    pub pass: u32,
    /// RFC 3339 UTC.
    pub at: String,
    #[serde(default)]
    pub state: FollowUpState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<String>,
    /// RNF-FR-OBWT: the task an accept created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "draftId")]
    pub task_id: Option<String>,
    /// RNF-FR-GWOJ: the feature that the task belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "changeRequestFeatureId")]
    pub task_feature_id: Option<String>,
}

/// RNF contract surface `FollowUpDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FollowUpDecision {
    /// Accept it, add its task to the plan, and approve that task alone.
    Go,
    /// Accept it and add its task to the plan.
    Plan,
    Accept,
    Dismiss,
}
