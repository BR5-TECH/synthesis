//! The review verdict of a run (`../ai/GRL-graduation-loop.md` GRL-FR-VIAT).

use super::*;

/// GRL-FR-VIAT: how serious a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSeverity {
    Critical,
    Major,
    Minor,
}

impl ReviewSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::Major => "major",
            Self::Minor => "minor",
        }
    }
}

/// GRL-FR-VIAT: one problem, stated once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFinding {
    /// GRL-FR-FZAB: `R<pass>.<n>`, given by the application when it records the
    /// verdict. Absent on a finding recorded before findings had an ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub severity: ReviewSeverity,
    pub description: String,
    /// Project-relative; may name a path that does not exist yet. An agent
    /// answers with the snake_case name of its contract, and with `null` for
    /// none (EAC-FR-44).
    #[serde(default, alias = "affected_files", deserialize_with = "null_as_empty")]
    pub affected_files: Vec<String>,
    /// Directly actionable by the next work turn.
    pub correction: String,
    /// OPU-FR-EPXL: `work` or `plan`, and `work` where absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<FindingKind>,
}

/// OPU-FR-EPXL: whether a finding is about the work or about the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    Work,
    Plan,
}

impl ReviewFinding {
    /// OPU-FR-EPXL: a finding of the kind `plan`.
    pub fn is_plan(&self) -> bool {
        self.kind == Some(FindingKind::Plan)
    }
}

/// GRL-FR-AXSN: what a review says about one open finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorStatus {
    Resolved,
    Unresolved,
}

/// GRL-FR-AXSN: the re-check of one open finding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PriorCheck {
    /// An ID of `input.open_findings`.
    pub id: String,
    pub status: PriorStatus,
    /// What is still wrong, where the finding is unresolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// EAC-FR-ZVUW: a `null` list is the empty list.
fn null_as_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// GRL-FR-VIAT: what a review turn answers with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewVerdict {
    /// `ready` or `revise`, and nothing else.
    pub verdict: ReviewOutcome,
    /// Never blank.
    pub rationale: String,
    /// New findings alone; empty for `ready`.
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
    /// GRL-FR-AXSN: one entry for each open finding of the input, in its order.
    #[serde(default, alias = "prior_findings", deserialize_with = "null_as_empty")]
    pub prior_findings: Vec<PriorCheck>,
}

/// GRL-FR-VIAT: the two verdicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewOutcome {
    Ready,
    Revise,
}

/// GRL-FR-BBYM: what a review found for one behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorState {
    Confirmed,
    NotClear,
}

/// GRL-FR-BBYM: one behavior that the prompt asks for, and what the `ready`
/// review found for it. Information for the author: nothing depends on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorCheck {
    pub behavior: String,
    pub state: BehaviorState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl BehaviorCheck {
    const MAX_ENTRIES: usize = 100;
    const BEHAVIOR_MAX_CHARS: usize = 300;
    const NOTE_MAX_CHARS: usize = 1_000;

    /// GRL-FR-BBYM: read the list of an answer, on its own. A list with a wrong
    /// entry, or with too many, is no list: a shorter one gives a wrong count.
    pub fn read_list(value: &serde_json::Value) -> Option<Vec<Self>> {
        let clip = |text: &str, max: usize| text.trim().chars().take(max).collect::<String>();
        let mut list: Vec<Self> = serde_json::from_value(value.clone()).ok()?;
        if list.len() > Self::MAX_ENTRIES || list.iter().any(|b| b.behavior.trim().is_empty()) {
            return None;
        }
        for entry in &mut list {
            entry.behavior = clip(&entry.behavior, Self::BEHAVIOR_MAX_CHARS);
            let note = entry.note.take().map(|note| clip(&note, Self::NOTE_MAX_CHARS));
            entry.note = note.filter(|note| !note.is_empty());
        }
        Some(list)
    }
}
