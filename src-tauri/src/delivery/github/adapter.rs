//! GDP-FR-UPXR: the tracker adapter, the one boundary of all tracker access.
//!
//! An adapter is bound to one repository and to the credential it sends, so
//! the plan logic above it never holds a secret. Every value here is what the
//! tracker said, in the terms of this module. The read cache (GDP-FR-YOSF)
//! stores these values as they are, so they serialize. Every error is a fixed
//! code that carries no request text.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// The repository an adapter is bound to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerRepository {
    pub host: String,
    pub owner: String,
    pub name: String,
}

impl TrackerRepository {
    /// Whether `owner/name` is this repository. GitHub names compare without
    /// case.
    pub fn is(&self, owner: &str, name: &str) -> bool {
        self.owner.eq_ignore_ascii_case(owner) && self.name.eq_ignore_ascii_case(name)
    }

    /// RTK-FR-WOLG, RPR-FR-DFKO: whether `address` on `host` is an issue of this
    /// repository.
    pub fn is_page(&self, host: &str, address: &IssueAddress) -> bool {
        self.host.eq_ignore_ascii_case(host) && self.is(&address.owner, &address.repo)
    }
}

/// An issue that a relation names: a parent or a blocker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueLink {
    pub owner: String,
    pub repo: String,
    pub number: u64,
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// `open` or `closed`.
    #[serde(default)]
    pub state: String,
}

/// GDP-FR-KIMT: an issue of any repository of the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueAddress {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

/// GitHub's reason for a closed issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StateReason {
    Completed,
    NotPlanned,
    Duplicate,
    Reopened,
}

/// One issue with the fields a plan reads (GDP-FR-NFWA, GDP-FR-QGFO).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerIssue {
    pub number: u64,
    pub url: String,
    /// The GitHub node ID, which a Project write names.
    #[serde(default)]
    pub node_id: String,
    /// The repository the issue is in.
    pub owner: String,
    pub repo: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// `open` or `closed`.
    pub state: String,
    #[serde(default)]
    pub state_reason: Option<StateReason>,
    #[serde(default)]
    pub issue_type: Option<String>,
    #[serde(default)]
    pub milestone: Option<u64>,
    #[serde(default)]
    pub parent: Option<IssueLink>,
    #[serde(default)]
    pub blocked_by: Vec<IssueLink>,
    /// GDP-FR-QGFO: the logins of the assignees, in GitHub order. A read
    /// cache from before this field reads as no assignee.
    #[serde(default)]
    pub assignees: Vec<String>,
    /// GDP-FR-PHUU, GDP-FR-AWXU: the label names of the issue. A read cache
    /// from before this field reads as no label.
    #[serde(default)]
    pub labels: Vec<String>,
    pub updated_at: String,
}

/// One milestone of the repository (GDP-FR-MYLM).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerMilestone {
    pub number: u64,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// `open` or `closed`.
    pub state: String,
    /// A calendar date `YYYY-MM-DD`.
    #[serde(default)]
    pub due: Option<String>,
    pub updated_at: String,
    /// GDP-FR-HWLN: the RFC 3339 instant of the creation, or empty where the
    /// read did not give it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created_at: String,
}

/// What one Project item holds.
// The enum is the serde form of a cache record, held once per Project item
// in one list, so a box would save no memory that matters.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemContent {
    Issue(TrackerIssue),
    PullRequest,
    Draft,
}

/// One item of the Project, with its `Status` value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectItemRead {
    pub item_id: String,
    #[serde(default)]
    pub status: Option<String>,
    /// GDP-FR-AWXU: the option name of the item's `Priority` field, or `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<String>,
    pub content: ItemContent,
}

/// One option of the Project's `Status` field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusChoice {
    pub id: String,
    pub name: String,
}

/// The Project's single-select `Status` field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusFieldRead {
    pub field_id: String,
    pub options: Vec<StatusChoice>,
}

impl StatusFieldRead {
    /// The field in the terms of GitHub polling, so its status resolution
    /// (GPP-FR-VXSB) applies.
    pub fn as_polling(&self) -> crate::github_polling::client::StatusField {
        crate::github_polling::client::StatusField {
            field_id: self.field_id.clone(),
            options: self
                .options
                .iter()
                .map(|o| crate::github_polling::client::StatusOption {
                    id: o.id.clone(),
                    name: o.name.clone(),
                })
                .collect(),
        }
    }
}

/// The selected Project as one read found it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRead {
    pub node_id: String,
    pub title: String,
    #[serde(default)]
    pub short_description: String,
    #[serde(default)]
    pub owner_login: String,
    #[serde(default)]
    pub number: u64,
    /// DSR-FR-EDHP, GDP-FR-PIAQ: the HTTPS address of the Project on GitHub.
    /// A cache of an earlier version has none and reads as empty.
    #[serde(default)]
    pub url: String,
    /// The options of the `Status` field, in the order of the field, or `None`
    /// where the Project has no single-select field named `Status`.
    #[serde(default)]
    pub status_field: Option<StatusFieldRead>,
    /// GDP-FR-AWXU: the options of the single-select field named `Priority`,
    /// or `None` where the Project has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_field: Option<StatusFieldRead>,
    /// Every item, in Project order.
    pub items: Vec<ProjectItemRead>,
}

/// The values of a new issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewIssue {
    pub title: String,
    pub body: String,
    pub issue_type: Option<String>,
    pub milestone: Option<u64>,
    /// GDP-FR-RMNF: names of existing repository labels, already checked.
    pub labels: Vec<String>,
}

/// The fields an issue update writes. A `None` field is not written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueChange {
    pub title: Option<String>,
    pub body: Option<String>,
    pub issue_type: Option<String>,
}

/// The values of a new milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMilestone {
    pub title: String,
    pub description: String,
    pub due: Option<String>,
}

/// The fields a milestone update writes. A `None` field is not written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilestoneChange {
    pub title: Option<String>,
    pub description: Option<String>,
    pub due: Option<Option<String>>,
}

/// The reason an issue is closed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseWith {
    Completed,
    NotPlanned,
}

/// GDP-FR-QFQF: one issue in full, as one read of the tracker found it. The
/// read cache never holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueDetail {
    pub number: u64,
    pub url: String,
    /// The repository the issue is in.
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub body: String,
    /// `open` or `closed`.
    pub state: String,
    pub state_reason: Option<StateReason>,
    pub issue_type: Option<String>,
    pub labels: Vec<String>,
    pub milestone: Option<u64>,
    pub milestone_title: Option<String>,
    pub parent: Option<IssueLink>,
    pub sub_issues: Vec<IssueLink>,
    pub blocked_by: Vec<IssueLink>,
    /// The `Status` of the issue on the selected Project, or `None`.
    pub status: Option<String>,
    pub updated_at: String,
}

/// RTK-FR-TMLD: one ticket as GitHub holds it now, in the plan or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketDetail {
    /// The issue. Its `Status` is absent, because a ticket has no Project.
    pub issue: IssueDetail,
    /// The GitHub node ID, which a Project write names.
    pub node_id: String,
    /// The login of the person who wrote the ticket.
    pub writer: Option<String>,
    /// RTK-FR-WZYG: how many comments the ticket has. No text of one is read.
    pub comments: u64,
}

/// RTK-FR-ETSG: what a number of the repository names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TicketRead {
    Ticket(Box<TicketDetail>),
    PullRequest,
    Missing,
}

/// LUI-FR-PCUY: one open issue of the repository, with no text and no comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenIssue {
    pub number: u64,
    pub url: String,
    pub title: String,
    pub issue_type: Option<String>,
    pub labels: Vec<String>,
}

/// LUI-FR-TVLO: what one read of the open issues gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenIssues {
    pub issues: Vec<OpenIssue>,
    /// The repository holds more open issues than the read takes.
    pub cut: bool,
}

/// GDP-FR-UPXR: every tracker operation of the plan. `github` is the one
/// adapter; a test uses a fake that makes no network request.
pub trait TrackerAdapter: Send + Sync {
    /// The bound repository.
    fn repository(&self) -> &TrackerRepository;

    /// The Project with its `Status` field and every item, page by page.
    fn read_project(&self, project_id: &str) -> Result<ProjectRead, String>;

    /// Every milestone of the repository, open and closed.
    fn read_milestones(&self) -> Result<Vec<TrackerMilestone>, String>;

    /// One issue of the repository, or `None` where none exists or the number
    /// is a pull request.
    fn read_issue(&self, number: u64) -> Result<Option<TrackerIssue>, String>;

    /// One milestone of the repository, or `None` where none exists.
    fn read_milestone(&self, number: u64) -> Result<Option<TrackerMilestone>, String>;

    /// The issue Types the repository offers. Empty where it offers none.
    fn list_issue_types(&self) -> Result<Vec<String>, String>;

    /// GDP-FR-WMQK: create an issue. A create goes again after a rate limit
    /// only, and only where no issue of an earlier attempt exists. A create
    /// with no answer is `github_outcome_unknown`.
    fn create_issue(&self, issue: &NewIssue) -> Result<TrackerIssue, String>;

    /// GDP-FR-LQWE: the newest issue of the repository with the exact title
    /// `title`, created by the token's user at the RFC 3339 instant `since`
    /// or later, or `None`.
    fn find_created_issue(&self, title: &str, since: &str) -> Result<Option<TrackerIssue>, String>;

    /// GDP-FR-LQWE: issues that a lookup of a create never takes, because
    /// other items of the same batch hold them.
    fn exclude_from_lookup(&self, numbers: &[u64]);

    fn update_issue(&self, number: u64, change: &IssueChange) -> Result<(), String>;

    /// Make `parent` the parent of `number`, or remove the parent `current`
    /// where `parent` is `None`.
    fn set_parent(
        &self,
        number: u64,
        current: Option<&IssueLink>,
        parent: Option<u64>,
    ) -> Result<(), String>;

    fn set_milestone(&self, number: u64, milestone: Option<u64>) -> Result<(), String>;

    fn add_blocked_by(&self, number: u64, blocker: u64) -> Result<(), String>;

    fn remove_blocked_by(&self, number: u64, blocker: u64) -> Result<(), String>;

    /// The issue at an address, or `None` where the token reads none.
    fn read_address(&self, address: &IssueAddress) -> Result<Option<IssueLink>, String>;

    fn add_external_blocker(&self, number: u64, blocker: &IssueAddress) -> Result<(), String>;

    fn remove_external_blocker(&self, number: u64, blocker: &IssueAddress) -> Result<(), String>;

    /// Add the issue with the node ID `issue_node_id` to the Project, and
    /// return the ID of the new Project item.
    fn add_project_item(&self, project_id: &str, issue_node_id: &str) -> Result<String, String>;

    fn remove_project_item(&self, project_id: &str, item_id: &str) -> Result<(), String>;

    fn create_milestone(&self, milestone: &NewMilestone) -> Result<TrackerMilestone, String>;

    fn update_milestone(&self, number: u64, change: &MilestoneChange) -> Result<(), String>;

    fn close_milestone(&self, number: u64) -> Result<(), String>;

    /// GDP-FR-SMOP: reopen a closed milestone.
    fn reopen_milestone(&self, number: u64) -> Result<(), String>;

    /// GDP-FR-SMOP: the numbers of the open issues of a milestone, read now.
    /// A pull request is not an issue.
    fn read_milestone_open_issues(&self, number: u64) -> Result<Vec<u64>, String>;

    fn close_issue(&self, number: u64, reason: CloseWith) -> Result<(), String>;

    /// GDP-FR-QFQF: the names of every label of the repository.
    fn list_labels(&self) -> Result<Vec<String>, String>;

    /// GDP-FR-QFQF: the `Status` field of the Project with its options, or
    /// `None` where the Project has none.
    fn read_status_field(&self, project_id: &str) -> Result<Option<StatusFieldRead>, String>;

    /// GDP-FR-QFQF: one issue in full, with its `Status` on the Project
    /// `project_id`. `None` where no issue has the number, or the number is a
    /// pull request.
    fn read_issue_detail(
        &self,
        number: u64,
        project_id: &str,
    ) -> Result<Option<IssueDetail>, String>;

    /// RTK-FR-TMLD, RTK-FR-ETSG: the ticket with this number, in the plan or not.
    fn read_ticket(&self, number: u64) -> Result<TicketRead, String>;

    /// LUI-FR-WMBT, LUI-FR-TVLO: the open issues of the repository, the oldest
    /// first, with no text and no comment.
    fn read_open_issues(&self) -> Result<OpenIssues, String>;

    /// GDP-FR-ICDW: add labels that exist to an issue.
    fn add_labels(&self, number: u64, labels: &[String]) -> Result<(), String>;

    /// GDP-FR-ICDW: remove one label from an issue.
    fn remove_label(&self, number: u64, label: &str) -> Result<(), String>;

    /// GDP-FR-IPZP: create a label in the repository.
    fn create_label(&self, name: &str) -> Result<(), String>;

    /// GDP-FR-QFQF: the logins of the people that an issue can be assigned to.
    fn list_assignable(&self) -> Result<Vec<String>, String>;

    /// GDP-FR-OWYX. GitHub answers with success also where it ignores a login.
    fn add_assignees(&self, number: u64, logins: &[String]) -> Result<(), String>;

    fn remove_assignees(&self, number: u64, logins: &[String]) -> Result<(), String>;

    /// GDP-FR-UPXR, GDP-FR-JSPL: the single-select `Priority` field of the
    /// Project with its options, or `None` where the Project has none.
    fn read_priority_field(&self, project_id: &str) -> Result<Option<StatusFieldRead>, String>;

    /// GDP-FR-KOWL, GDP-FR-JSPL: set a single-select field of a Project item
    /// (`Status` or `Priority`) to the option `option_id` of the field
    /// `field_id`.
    fn set_project_status(
        &self,
        project_id: &str,
        item_id: &str,
        field_id: &str,
        option_id: &str,
    ) -> Result<(), String>;
}

/// Makes the adapter of one repository with one secret.
pub trait TrackerConnector: Send + Sync {
    fn connect(&self, repository: &TrackerRepository, secret: &str) -> Arc<dyn TrackerAdapter>;

    /// GDP-FR-CZSY: the adapter, with `log` to report each failed attempt.
    fn connect_logged(
        &self,
        repository: &TrackerRepository,
        secret: &str,
        log: super::http::retry::AttemptLog,
    ) -> Arc<dyn TrackerAdapter> {
        let _ = log;
        self.connect(repository, secret)
    }
}

/// The managed seam, so a test drives the plan against a fake adapter.
pub struct TrackerSeam(pub Arc<dyn TrackerConnector>);

impl Default for TrackerSeam {
    fn default() -> Self {
        TrackerSeam(Arc::new(super::http::HttpConnector))
    }
}
