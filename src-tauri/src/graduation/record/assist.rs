//! Assisted work of a run (`AWK-assisted-work.md`): what the watch of its open
//! pull request read, and the maintainer attempt that it started.

use serde::{Deserialize, Serialize};

/// AWK-FR-DZHY: why a run waits, as a typed code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistWaitReason {
    CreatingPullRequest,
    WaitsForAgent,
    AgentFixingCheck,
    AgentFixingConflict,
    AgentUpdatingBranch,
    AgentFixingReview,
    CheckFailed,
    HasConflict,
    ChangesRequested,
    WaitsForChecks,
    WaitsForReview,
    WaitsForMerge,
}

/// AWK-FR-BVSO: whether assistance works on a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistMode {
    On,
    #[default]
    Off,
    /// The author stopped assistance for this run (AWK-FR-XNAG).
    Stopped,
    /// AWK-FR-KRNE: no token or no agent.
    Unavailable,
}

/// AWK-FR-BVSO: the last thing that assistance did on a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistActionKind {
    AttemptStarted,
    Pushed,
    PushRefused,
    NoChange,
    AuthorPushed,
    Stopped,
}

impl AssistActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AttemptStarted => "attempt_started",
            Self::Pushed => "pushed",
            Self::PushRefused => "push_refused",
            Self::NoChange => "no_change",
            Self::AuthorPushed => "author_pushed",
            Self::Stopped => "stopped",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistAction {
    pub kind: AssistActionKind,
    /// RFC 3339 UTC.
    pub at: String,
}

/// AWK-FR-JXCD: what asks the agent for work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistTriggerKind {
    FailedCheck,
    Conflict,
    BaseMoved,
    ChangesRequested,
}

impl AssistTriggerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FailedCheck => "failed_check",
            Self::Conflict => "conflict",
            Self::BaseMoved => "base_moved",
            Self::ChangesRequested => "changes_requested",
        }
    }

    /// AWK-FR-EDVC: whether the attempt merges the target branch.
    pub fn merges_target(self) -> bool {
        matches!(self, Self::Conflict | Self::BaseMoved)
    }
}

/// AWK-FR-MPSU: one trigger with the key that makes it act one time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistTrigger {
    pub kind: AssistTriggerKind,
    pub key: String,
}

/// One check of the head commit that failed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FailedCheck {
    pub name: String,
    pub conclusion: String,
    pub url: Option<String>,
    /// The id of a GitHub Actions job, whose log the context reads.
    pub job_id: Option<u64>,
}

/// The newest decision of one reviewer that requests changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestedChange {
    pub review_id: u64,
    pub author: String,
}

/// AWK-FR-QZLN: the pull request as one read found it. It holds no text that a
/// person or a tool wrote, except the names of checks and of reviewers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PullRequestRead {
    pub head_sha: String,
    /// The tip of the target branch.
    pub target_tip: String,
    /// Whether the head does not hold the target tip.
    pub behind: bool,
    /// `None` while GitHub does not know.
    pub mergeable: Option<bool>,
    /// Whether a required review or rule holds the merge.
    pub blocked: bool,
    pub failed_checks: Vec<FailedCheck>,
    pub pending_checks: bool,
    pub requested_changes: Vec<RequestedChange>,
    pub approvals: u32,
}

/// The maintainer attempt that runs, or that waits for its dispatch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AssistAttempt {
    pub triggers: Vec<AssistTrigger>,
    /// The head of the stream branch on the remote at the start.
    pub start_head: String,
    /// The target tip at the start.
    pub target_tip: String,
    /// Whether the stream working copy was prepared (AWK-FR-AUXP).
    pub prepared: bool,
    /// Set before the first write of the preparation, so a preparation that a
    /// crash cut is not read as work of the author (AWK-FR-HWSB).
    pub preparing: bool,
    /// The second parent of the commit of this attempt (AWK-FR-EDVC).
    pub merge_parent: Option<String>,
    /// The base commit of the run before the attempt, put back at its end.
    pub original_base: Option<String>,
    /// AWK-FR-IOWZ: the context that each turn carries.
    pub context: Option<MaintenanceInput>,
    /// Set when something outside the attempt ended it (AWK-FR-SAKY). The loop
    /// that still stands in the run then cleans the working copy.
    pub ending: Option<AssistActionKind>,
    /// The work turns the run had made before the attempt, so only its first
    /// work turn resumes the session of the run (AWK-FR-OSMC).
    pub work_turns_at_start: u32,
}

/// AWK-FR-IOWZ: one failed check as the agent reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceCheck {
    pub name: String,
    pub conclusion: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub log_excerpt: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceReview {
    pub author: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceComment {
    pub author: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub line: Option<u64>,
    pub body: String,
}

/// AWK-FR-IOWZ: `input.maintenance`, in snake_case on the wire. Its text comes
/// from other people and tools (AWK-FR-LHBF).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceInput {
    pub triggers: Vec<AssistTriggerKind>,
    pub target_branch: String,
    pub target_tip: String,
    #[serde(default)]
    pub failed_checks: Vec<MaintenanceCheck>,
    #[serde(default)]
    pub conflicting_paths: Vec<String>,
    #[serde(default)]
    pub reviews: Vec<MaintenanceReview>,
    #[serde(default)]
    pub review_comments: Vec<MaintenanceComment>,
    #[serde(default)]
    pub truncated: bool,
}

/// AWK-FR-BVSO: `assist` of a run record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunAssist {
    pub attempts_used: u32,
    pub attempt_limit: u32,
    pub mode: AssistMode,
    pub wait_reason: Option<AssistWaitReason>,
    pub last_action: Option<AssistAction>,
    /// AWK-FR-XNAG: the author stopped assistance for this run.
    pub stopped: bool,
    /// The pull request whose triggers and attempts this record counts
    /// (AWK-FR-CWKF).
    pub pull_request_number: Option<u64>,
    /// AWK-FR-MPSU: the keys of the triggers that started an attempt.
    pub handled_keys: Vec<String>,
    pub attempt: Option<AssistAttempt>,
    /// The last read that answered (AWK-FR-HGPA).
    pub read: Option<PullRequestRead>,
    /// The head of the stream branch that the application last pushed or saw
    /// at the start of an attempt (AWK-FR-SAKY).
    pub known_head: Option<String>,
}

impl RunAssist {
    /// Record what assistance did, with the time.
    pub fn note(&mut self, kind: AssistActionKind, at: String) {
        self.last_action = Some(AssistAction { kind, at });
    }
}
