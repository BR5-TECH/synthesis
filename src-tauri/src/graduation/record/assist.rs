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
    CheckFailed,
    HasConflict,
    /// An attempt of an earlier build could work on a review.
    #[serde(alias = "agent_fixing_review")]
    ChangesRequested,
    /// AWK-FR-EABR: a check that no change of the branch repairs.
    CheckNeedsAuthor,
    /// AWK-FR-ABAJ: GitHub refused the read of the checks.
    ChecksUnreadable,
    /// The branch must hold the newest base commit before the merge.
    BranchBehind,
    WaitsForChecks,
    WaitsForReview,
    WaitsForMerge,
}

impl AssistWaitReason {
    /// CLH-FR-TWUH: whether the wait ends with no act of a person: a remote
    /// answers, or an agent starts.
    pub fn ends_by_itself(self) -> bool {
        match self {
            Self::CreatingPullRequest
            | Self::WaitsForAgent
            | Self::AgentFixingCheck
            | Self::AgentFixingConflict
            | Self::AgentUpdatingBranch
            | Self::WaitsForChecks => true,
            Self::CheckFailed
            | Self::HasConflict
            | Self::ChangesRequested
            | Self::CheckNeedsAuthor
            | Self::ChecksUnreadable
            | Self::BranchBehind
            | Self::WaitsForReview
            | Self::WaitsForMerge => false,
        }
    }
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
    /// AWK-FR-VKTD: the application brought the branch up to its target, with no
    /// agent.
    BranchUpdated,
    /// AWK-FR-BKVP, AWK-FR-QRUZ: the attempt ended before its first turn, and can
    /// start again later.
    Postponed,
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
            Self::BranchUpdated => "branch_updated",
            Self::Postponed => "postponed",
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
    /// AWK-FR-QRUZ: only in a record of an earlier build. Nothing makes it, and
    /// an attempt that holds it ends.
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

/// One check of the head commit that failed, and that a change can repair
/// (AWK-FR-EABR).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FailedCheck {
    pub name: String,
    pub conclusion: String,
    pub url: Option<String>,
    /// The id of a GitHub Actions job, whose log the context reads.
    pub job_id: Option<u64>,
}

/// AWK-FR-QZLN: the pull request as one read found it. It holds no text that a
/// person or a tool wrote, except the names of checks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PullRequestRead {
    pub head_sha: String,
    /// The branch that the pull request targets now. GitHub can have changed it
    /// after the run recorded its own.
    pub target_branch: String,
    /// The tip of that branch, read only where a trigger needs it.
    pub target_tip: String,
    /// Whether GitHub holds the merge because the head does not hold that tip.
    pub behind: bool,
    /// `None` while GitHub does not know.
    pub mergeable: Option<bool>,
    /// Whether a required review or rule holds the merge.
    pub blocked: bool,
    pub failed_checks: Vec<FailedCheck>,
    pub pending_checks: bool,
    /// AWK-FR-AGWF: a check run is queued or in progress.
    pub running_checks: bool,
    /// AWK-FR-EABR: a check ended in a way that only the author can settle.
    pub author_checks: bool,
    /// AWK-FR-ABAJ: GitHub refused a source of the checks.
    pub unreadable_checks: bool,
    /// Whether the newest decision of a reviewer requests changes. It is shown,
    /// and it starts nothing (AWK-FR-QRUZ).
    pub changes_requested: bool,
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
    /// AWK-FR-VKTD: no agent works on this attempt. The preparation decides it
    /// one time. An attempt that an earlier build prepared reads false, because
    /// its agent can have changed the working copy.
    pub clean_update: bool,
    /// The second parent of the commit of this attempt (AWK-FR-EDVC).
    pub merge_parent: Option<String>,
    /// The base commit of the run before the attempt, put back at its end.
    pub original_base: Option<String>,
    /// AWK-FR-IOWZ: the context that each turn carries.
    pub context: Option<MaintenanceInput>,
    /// Set when something outside the attempt ended it (AWK-FR-SAKY). The loop
    /// that still stands in the run then cleans the working copy.
    pub ending: Option<AssistActionKind>,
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

/// AWK-FR-IOWZ: `input.maintenance`, in snake_case on the wire. Its text comes
/// from tools (AWK-FR-LHBF), and none of it from a comment or a review
/// (AWK-FR-QRUZ).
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
    /// AWK-FR-BKVP: the preparations in a row that GitHub did not answer.
    pub postponed: u32,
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

#[cfg(test)]
mod tests {
    use super::*;

    // CLH-FR-TWUH: a run that waits for a person does not keep a host on.
    #[test]
    fn only_a_wait_with_no_person_ends_by_itself() {
        use AssistWaitReason::*;
        for (reason, by_itself) in [
            (CreatingPullRequest, true),
            (WaitsForAgent, true),
            (WaitsForChecks, true),
            (CheckNeedsAuthor, false),
            (WaitsForReview, false),
            (WaitsForMerge, false),
        ] {
            assert_eq!(reason.ends_by_itself(), by_itself, "{reason:?}");
        }
    }

    // AWK-FR-QRUZ: a record of an earlier build still loads, without the text of
    // its reviews.
    #[test]
    fn a_record_with_a_review_loads_without_its_text() {
        let old = serde_json::json!({
            "waitReason": "agent_fixing_review",
            "read": { "requestedChanges": [{ "reviewId": 7, "author": "kim" }] },
            "attempt": {
                "triggers": [{ "kind": "changes_requested", "key": "review:7" }],
                "context": { "triggers": ["changes_requested"], "target_branch": "main",
                             "target_tip": "t",
                             "reviews": [{ "author": "kim", "body": "Run it." }] },
            },
        });
        let old: RunAssist = serde_json::from_value(old).expect("it loads");
        assert_eq!(old.wait_reason, Some(AssistWaitReason::ChangesRequested));
        assert!(!serde_json::to_string(&old).unwrap().contains("Run it."));
    }
}
