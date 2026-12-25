//! The shapes of the merge rule (`FMR-factory-merge-rule.md` "Contract
//! surface"), and the state that follows from the reasons. Pure.

use serde::{Deserialize, Serialize};

use crate::project_settings::factory_settings::MergeRule;

/// FMR-FR-RXVB, FMR-FR-FKHC: why a pull request is not green.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeReason {
    ChecksPending,
    MergeabilityUnknown,
    AssistanceWorks,
    ReviewNotReady,
    NoChecks,
    CheckFailed,
    ChecksUnreadable,
    BehaviorUnclear,
    ChangesRequested,
    Conflict,
    BranchBehind,
    HeadMoved,
    BlockedByGithub,
    MergeRefused,
    NoPullRequest,
    PullRequestClosed,
}

impl MergeReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ChecksPending => "checks_pending",
            Self::MergeabilityUnknown => "mergeability_unknown",
            Self::AssistanceWorks => "assistance_works",
            Self::ReviewNotReady => "review_not_ready",
            Self::NoChecks => "no_checks",
            Self::CheckFailed => "check_failed",
            Self::ChecksUnreadable => "checks_unreadable",
            Self::BehaviorUnclear => "behavior_unclear",
            Self::ChangesRequested => "changes_requested",
            Self::Conflict => "conflict",
            Self::BranchBehind => "branch_behind",
            Self::HeadMoved => "head_moved",
            Self::BlockedByGithub => "blocked_by_github",
            Self::MergeRefused => "merge_refused",
            Self::NoPullRequest => "no_pull_request",
            Self::PullRequestClosed => "pull_request_closed",
        }
    }

    /// FMR-FR-RXVB: a reason that ends with no act of the author.
    fn ends_alone(self) -> bool {
        matches!(self, Self::ChecksPending | Self::MergeabilityUnknown | Self::AssistanceWorks)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReasonLine {
    pub code: MergeReason,
    /// The names of the checks, or the message of GitHub.
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeColor {
    Green,
    Pending,
    NotGreen,
}

/// FOR contract surface `MergeState`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MergeState {
    pub state: MergeColor,
    pub head: Option<String>,
    pub reasons: Vec<ReasonLine>,
    pub rule: MergeRule,
}

/// FMR-FR-FWGM: what one run record says about its pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeFinding {
    pub head: Option<String>,
    pub reasons: Vec<ReasonLine>,
}

impl MergeFinding {
    /// FMR-FR-XANN, FMR-FR-RXVB, FMR-FR-FKHC: the state with the rule that
    /// applies and the refusal of GitHub for this head.
    pub fn state(&self, rule: MergeRule, refusal: Option<&MergeRefusal>) -> MergeState {
        let mut reasons = self.reasons.clone();
        if let Some(refusal) = refusal.filter(|r| self.head.as_deref() == Some(r.head.as_str())) {
            reasons.push(ReasonLine {
                code: MergeReason::MergeRefused,
                detail: refusal.message.clone(),
            });
        }
        let state = if reasons.is_empty() && self.head.is_some() {
            MergeColor::Green
        } else if reasons.iter().all(|r| r.code.ends_alone()) {
            MergeColor::Pending
        } else {
            MergeColor::NotGreen
        };
        MergeState { state, head: self.head.clone(), reasons, rule }
    }
}

/// FMR-FR-HXTN: who decided the merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergedBy {
    Rule,
    Author,
}

impl MergedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Author => "author",
        }
    }
}

/// FMR-FR-HXTN: how a merge was made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRecord {
    pub by: MergedBy,
    pub head: String,
    pub at: String,
    /// The reasons that the author accepted.
    #[serde(default)]
    pub accepted: Vec<MergeReason>,
}

/// FMR-FR-FQVU: the refusal of GitHub for one head.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRefusal {
    pub head: String,
    #[serde(default)]
    pub message: Option<String>,
}
