//! The pull request a run ends in (`RPR-run-pull-request.md`).
//!
//! These are the shapes only. A run records the branch it targets, the pull
//! request it ended in, and the typed note of a run that ended with a push alone
//! or with a refused end. A record written before these fields existed reads
//! them as `None`.

use serde::{Deserialize, Serialize};

/// RPR-FR-AWLL: the state of a pull request, as the application last read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullRequestState {
    Open,
    Merged,
    /// Closed with no merge.
    Closed,
}

impl PullRequestState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Closed => "closed",
        }
    }
}

/// RPR-FR-AWLL: the pull request one or more runs of a stream ended in.
///
/// Every run of the stream that ended in that pull request holds the same
/// record. Both instants are RFC 3339 UTC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPullRequest {
    pub number: u64,
    pub url: String,
    pub state: PullRequestState,
    /// The stream branch.
    pub head: String,
    /// The target branch.
    pub base: String,
    pub created_at: String,
    pub state_checked_at: String,
}

/// RPR-FR-WWSJ: why a completed run holds no pull request, as a typed code.
///
/// Never a free text. The first three are RPR-FR-JOEU, the others are
/// RPR-FR-PVKG, RPR-FR-CRRJ, RPR-FR-HVZD and RPR-FR-DOAV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullRequestNote {
    NoRemote,
    NotGithub,
    NoToken,
    PushFailed,
    CreateFailed,
    GithubAppFailed,
    ArchiveRefused,
}

impl PullRequestNote {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoRemote => "no_remote",
            Self::NotGithub => "not_github",
            Self::NoToken => "no_token",
            Self::PushFailed => "push_failed",
            Self::CreateFailed => "create_failed",
            Self::GithubAppFailed => "github_app_failed",
            Self::ArchiveRefused => "archive_refused",
        }
    }
}

/// RPR-FR-INSP: what `get_run_pull_request` answers, in camelCase on the wire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPullRequestStatus {
    pub target_branch: Option<String>,
    pub pull_request: Option<RunPullRequest>,
    pub pr_note: Option<PullRequestNote>,
}

/// RPR-FR-GXVM: what `refresh_stream_pull_requests` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamPullRequestRefresh {
    /// How many pull request states could not be read.
    pub unread: u32,
}
