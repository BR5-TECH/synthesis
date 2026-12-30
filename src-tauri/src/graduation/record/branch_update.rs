//! What a run records about its branch updates (`RBU-run-branch-update.md`).

use serde::{Deserialize, Serialize};

use super::GraduationResumeRef;

/// RBU-FR-MZEC: how one update ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchUpdateResult {
    Updated,
    UpToDate,
    Failed,
}

impl BranchUpdateResult {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Updated => "updated",
            Self::UpToDate => "up_to_date",
            Self::Failed => "failed",
        }
    }
}

/// RBU contract surface: one performed update.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchUpdate {
    pub pass: u32,
    pub requested_at: String,
    pub completed_at: String,
    pub source_branch: String,
    #[serde(default)]
    pub target_commit: Option<String>,
    pub result: BranchUpdateResult,
    /// RBU-FR-OMEF: the typed code of a failed update.
    #[serde(default)]
    pub failure: Option<String>,
    #[serde(default)]
    pub conflicting_paths: Vec<String>,
    #[serde(default)]
    pub updated_paths: u32,
}

/// RBU-FR-LVSE: an update the agent asked for and nobody performed yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchUpdateRequest {
    pub requested_at: String,
    pub pass: u32,
}

/// RBU-FR-CZWN: the trees of a write that did not end yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyingUpdate {
    /// The working copy before the write.
    pub before_tree: String,
    /// The working copy that the write makes.
    pub merged_tree: String,
}

/// The branch update state of one run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchUpdateState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested: Option<BranchUpdateRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applying: Option<ApplyingUpdate>,
    /// RBU-FR-SFLC: the merged target commits the next commit records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged_heads: Vec<String>,
    /// RBU-FR-LCAZ: the ids of review-turn messages a work turn carried.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handed_over: Vec<String>,
    /// RBU-FR-LCAZ: the session of the latest accepted work turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_session: Option<GraduationResumeRef>,
    /// RBU-FR-UAVE: the updates in a row that changed nothing.
    #[serde(default)]
    pub idle_updates: u32,
}

impl BranchUpdateState {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
