//! The shapes GitHub polling is described by, and its typed errors
//! (`../../specifications/core/GPP-github-polling.md` contract surface).

use serde::Serialize;

pub use crate::project_settings::{GithubPendingClaim, GithubPollingSettings};

/// GPP-FR-SUFH: the typed error vocabulary of this module. The GHP remote
/// refusals (GHP-FR-ZRFP) pass through unchanged.
pub const ERR_NO_PROJECT: &str = "no_project_open";
pub const ERR_UNCONFIGURED: &str = "polling_unconfigured";
pub const ERR_CONFIGURATION_INVALID: &str = "polling_configuration_invalid";
pub const ERR_INVALID_INTERVAL: &str = "invalid_interval";
pub const ERR_DUPLICATE_STATUS_OPTION: &str = "duplicate_status_option";
pub const ERR_PROJECT_UNAVAILABLE: &str = "project_unavailable";
pub const ERR_STATUS_FIELD_MISSING: &str = "status_field_missing";
pub const ERR_READY_OPTION_MISSING: &str = "ready_option_missing";
pub const ERR_IN_PROGRESS_OPTION_MISSING: &str = "in_progress_option_missing";
pub const ERR_GITHUB_UNREACHABLE: &str = "github_unreachable";
pub const ERR_REQUEST_FAILED: &str = "github_request_failed";
pub const ERR_TASK_NOT_READY: &str = "task_not_ready";
pub const ERR_CLAIM_PENDING: &str = "claim_pending";
pub const ERR_CLAIM_IN_PROGRESS: &str = "claim_in_progress";
pub const ERR_NO_PENDING_CLAIM: &str = "no_pending_claim";
pub const ERR_STATUS_UPDATE_FAILED: &str = "status_update_failed";
pub const ERR_PENDING_CLAIM_WRITE_FAILED: &str = "pending_claim_write_failed";
pub const ERR_SHADOW_CREATE_FAILED: &str = "shadow_task_create_failed";
pub const ERR_ISSUE_NOT_LISTED: &str = "issue_not_listed";

/// GPP-FR-DEZO: the name of the single-select field the statuses live in.
pub const STATUS_FIELD: &str = "Status";
/// GPP-FR-VXSB: the default names. An unset status name resolves to the
/// option that matches its default case-insensitively. A stored name never
/// falls back to them.
pub const READY: &str = "Ready";
pub const IN_PROGRESS: &str = "In Progress";
/// GPP-FR-BLVX: the default name of the Blocked status.
pub const BLOCKED: &str = "Blocked";
/// GPP-FR-BOQX: the GitHub issue type an eligible issue carries.
pub const TASK_TYPE: &str = "Task";

/// GPP-FR-TYOV: the event every surface follows. Kebab-case, because Tauri
/// rejects a space in an event name at `emit`.
pub const GITHUB_POLLING_CHANGED: &str = "github-polling-changed";

/// GPP-FR-EHRC: whether a code is one of the four configuration errors.
pub fn is_configuration_error(code: &str) -> bool {
    matches!(
        code,
        ERR_PROJECT_UNAVAILABLE
            | ERR_STATUS_FIELD_MISSING
            | ERR_READY_OPTION_MISSING
            | ERR_IN_PROGRESS_OPTION_MISSING
    )
}

/// GPP-FR-EHRC / GPP-FR-PUXT: the displayable text of a typed error.
pub fn error_text(code: &str) -> String {
    let text = match code {
        ERR_PROJECT_UNAVAILABLE => {
            "The selected GitHub Project cannot be found or the token cannot read it. Select \
             another Project, or give the token access to it."
        }
        ERR_STATUS_FIELD_MISSING => {
            "The selected GitHub Project has no single-select field named \"Status\". Add it to \
             the GitHub Project."
        }
        ERR_READY_OPTION_MISSING => {
            "The Ready status is not an option of the \"Status\" field of the selected GitHub \
             Project. Choose an option in Settings → GitHub and delivery → GitHub Project settings."
        }
        ERR_IN_PROGRESS_OPTION_MISSING => {
            "The In Progress status is not an option of the \"Status\" field of the selected \
             GitHub Project. Choose an option in Settings → GitHub and delivery → GitHub Project settings."
        }
        ERR_DUPLICATE_STATUS_OPTION => {
            "The Ready status and the In Progress status must be different options."
        }
        ERR_UNCONFIGURED => "No GitHub Project is selected for polling.",
        ERR_CONFIGURATION_INVALID => {
            "The GitHub Project configuration is not valid. Correct it in Settings → GitHub and delivery → GitHub Project settings."
        }
        ERR_INVALID_INTERVAL => "The polling interval must be 1, 5, 15, 30, or 60 minutes.",
        ERR_GITHUB_UNREACHABLE => "GitHub cannot be reached.",
        ERR_REQUEST_FAILED => "GitHub refused the request.",
        ERR_TASK_NOT_READY => "This issue is no longer ready on GitHub.",
        ERR_CLAIM_PENDING => "This issue is already claimed on this machine.",
        ERR_CLAIM_IN_PROGRESS => "A claim of this issue is already running.",
        ERR_NO_PENDING_CLAIM => "This issue has no pending claim.",
        ERR_STATUS_UPDATE_FAILED => {
            "The status of this issue on GitHub could not be set to the In Progress status."
        }
        ERR_PENDING_CLAIM_WRITE_FAILED => "The claim could not be recorded on this machine.",
        ERR_SHADOW_CREATE_FAILED => "The task for this issue could not be created.",
        ERR_ISSUE_NOT_LISTED => "This issue is not a listed ready issue of the polling repository.",
        ERR_NO_PROJECT => "No project is open.",
        other => {
            return crate::github_publication::remotes::refusal_reason(other);
        }
    };
    text.to_string()
}

/// GPP-FR-WYRP: one GitHub Project the token can read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubProjectOption {
    pub node_id: String,
    pub title: String,
    pub owner_login: String,
    pub number: u64,
}

/// GPP-FR-YNOT: the displayable text of a configuration error. A missing
/// status names the status and the Project; every other code has its fixed
/// text.
pub fn configuration_error_text(
    code: &str,
    missing_status: Option<&str>,
    project_title: Option<&str>,
) -> String {
    let label = match code {
        ERR_READY_OPTION_MISSING => "Ready",
        ERR_IN_PROGRESS_OPTION_MISSING => "In Progress",
        _ => return error_text(code),
    };
    let Some(status) = missing_status else {
        return error_text(code);
    };
    let project =
        project_title.map(|t| format!("\"{t}\"")).unwrap_or("the selected Project".into());
    format!(
        "The {label} status \"{status}\" is not an option of the \"Status\" field of the GitHub \
         Project {project}. Choose an option in Settings → GitHub and delivery → GitHub Project settings."
    )
}

/// GPP-FR-NNSJ: one option of the selected Project's `Status` field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubProjectStatusOption {
    pub id: String,
    pub name: String,
}

/// The four configuration states (GPP contract surface).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigurationState {
    Unset,
    Unchecked,
    Valid,
    Invalid,
}

/// GPP-FR-DEZO / GPP-FR-EHRC: the configuration as the view reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPollingConfiguration {
    pub state: ConfigurationState,
    pub error_code: Option<String>,
    pub error: Option<String>,
    /// GPP-FR-YNOT: the status name that resolves to no option.
    pub missing_status: Option<String>,
    pub project_title: Option<String>,
}

impl GithubPollingConfiguration {
    pub fn unset() -> Self {
        Self {
            state: ConfigurationState::Unset,
            error_code: None,
            error: None,
            missing_status: None,
            project_title: None,
        }
    }

    pub fn unchecked() -> Self {
        Self { state: ConfigurationState::Unchecked, ..Self::unset() }
    }

    pub fn valid(title: &str) -> Self {
        Self {
            state: ConfigurationState::Valid,
            error_code: None,
            error: None,
            missing_status: None,
            project_title: Some(title.to_string()),
        }
    }

    /// GPP-FR-EHRC / GPP-FR-YNOT: an invalid configuration with its cause.
    pub fn invalid(code: &str, title: Option<String>, missing_status: Option<String>) -> Self {
        Self {
            state: ConfigurationState::Invalid,
            error_code: Some(code.to_string()),
            error: Some(configuration_error_text(
                code,
                missing_status.as_deref(),
                title.as_deref(),
            )),
            missing_status,
            project_title: title,
        }
    }
}

/// GPP-FR-XSKT: one eligible issue of the last successful poll.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubReadyIssue {
    pub repository_host: String,
    pub repository_owner: String,
    pub repository_name: String,
    pub issue_number: u64,
    pub title: String,
    pub url: String,
    pub status: String,
}

/// GPP-FR-UBDE: one GitHub-shadow task of the active worktree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubShadowTaskRow {
    pub task_id: String,
    pub name: String,
    pub status: crate::tasks::TaskStatus,
    pub repository_host: String,
    pub repository_owner: String,
    pub repository_name: String,
    pub issue_number: u64,
    pub issue_url: String,
    pub project_node_id: String,
    pub locked: bool,
}

/// GPP-FR-RGNM: the polling repository.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepositoryRef {
    pub host: String,
    pub owner: String,
    pub name: String,
}

/// The whole polling state a surface renders (GPP contract surface).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPollingView {
    pub settings: GithubPollingSettings,
    pub configuration: GithubPollingConfiguration,
    pub repository: Option<RepositoryRef>,
    pub polling: bool,
    pub ready_issues: Vec<GithubReadyIssue>,
    pub stale: bool,
    pub last_error_code: Option<String>,
    pub last_error: Option<String>,
    pub last_success_at: Option<String>,
    pub pending_claims: Vec<GithubPendingClaim>,
    pub shadows: Vec<GithubShadowTaskRow>,
}

/// GPP-FR-CWGH: what a claim and a retry return.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubClaimResult {
    pub task_id: String,
    pub task_name: String,
}

/// GPP-FR-TYOV: one new issue in the event payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewIssue {
    pub issue_number: u64,
    pub title: String,
}

/// GPP-FR-TYOV: the event payload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPollingChanged {
    pub new_issues: Vec<NewIssue>,
}

/// The identity of one issue: repository host, owner and name (lowercase), and
/// the issue number (GPP-FR-QCAM, GPP-FR-YROY).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IssueKey {
    pub host: String,
    pub owner: String,
    pub name: String,
    pub number: u64,
}

impl IssueKey {
    pub fn new(host: &str, owner: &str, name: &str, number: u64) -> Self {
        Self {
            host: host.to_ascii_lowercase(),
            owner: owner.to_ascii_lowercase(),
            name: name.to_ascii_lowercase(),
            number,
        }
    }

    pub fn of_task(ready_issue: &GithubReadyIssue) -> Self {
        Self::new(
            &ready_issue.repository_host,
            &ready_issue.repository_owner,
            &ready_issue.repository_name,
            ready_issue.issue_number,
        )
    }
}
