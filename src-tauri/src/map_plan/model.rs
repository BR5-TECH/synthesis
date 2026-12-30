//! The shapes of a plan proposal (`MPR-map-plan-proposals.md`, Contract surface).
//! Field names on the wire are camelCase.

use serde::{Deserialize, Serialize};

use crate::comments::Participant;
use crate::flow_validation::model::Priority;

pub use super::plan_number::{ItemArg, PlanNumber, PlanSource};
pub use super::ticket::TicketRef;

/// MPR-FR-QUYY: the four states of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowState {
    Waiting,
    Accepted,
    Rejected,
    Failed,
}

/// MPR-FR-YLKL: why a row cannot be accepted yet, or for good.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowBlock {
    pub row_key: String,
    /// `waiting`, `rejected`, or `failed`.
    pub reason: RowState,
    /// MPR-FR-MDEP: whether the row waits for its parent row or for its
    /// milestone row.
    #[serde(default)]
    pub on: BlockOn,
}

/// MPR-FR-MDEP: what a blocked row waits for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockOn {
    #[default]
    Parent,
    Milestone,
}

/// MPR contract: the typed error of a row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowError {
    pub code: String,
    pub message: String,
    /// GDP-FR-MSVS: the code of the error that stopped a `partial_edit`.
    /// `None` for another code, and for a row stored before the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    /// MPR-FR-MKZB: whether a retry can succeed. Computed at each read.
    #[serde(default)]
    pub retryable: bool,
    /// MPR-FR-RTGH: the field that changed on GitHub since the proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<Box<RowConflict>>,
}

/// MPR-FR-RTGH: a field that is not as it was at the proposal. `current` is the
/// value that GitHub holds, for the title, the Type, and the Status alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowConflict {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// MPR-FR-TVOR: what the attempts of a `create_issue` or `modify_issue` row
/// wrote. A row keeps it until it is accepted.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowProgress {
    /// MPR-FR-CKKE: the RFC 3339 instant from which a retry looks for an issue
    /// that an earlier attempt made: the first attempt, less a margin for the
    /// clock of this machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_attempt_at: Option<String>,
    /// GDP-FR-WIJB: the issue that a create made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<crate::delivery::github::edits::CreatedIssue>,
    /// GDP-FR-WIJB: the fields that a change wrote.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields_done: Vec<String>,
    /// GDP-FR-WIJB: the `updated_at` of the issue after the last field write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_after: Option<String>,
    /// MPR-FR-KYHC: an attempt set the Ready status, and the approval of the
    /// item was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_error: Option<RowError>,
}

/// MPR contract: what an accepted row produced.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowResult {
    /// MPR-FR-MNTY: a GitHub number, or the id of the new Flow item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_number: Option<PlanNumber>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_url: Option<String>,
    /// MPR-FR-CMLR, MPR-FR-MMLS: the milestone that a milestone row made or
    /// changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone_number: Option<PlanNumber>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "draftId")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_changes: Option<Vec<String>>,
    /// MPR-FR-EDST: the names of the fields that the author edited at the
    /// accept. Absent where the row was accepted as the agent proposed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_fields: Option<Vec<String>>,
    /// MPR-FR-KYHC: the row set the Ready status, and the approval of the item
    /// was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_error: Option<RowError>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilestoneRef {
    pub number: PlanNumber,
    pub title: String,
}

/// MPR-FR-YLKL: the parent of a new issue: a plan issue, or an earlier row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParentRef {
    Issue(PlanNumber),
    Row(String),
}

/// MPR-FR-YLKL, MPR-FR-OUMM: the key of the row of the same proposal that a row
/// names as the parent: the parent of a new issue, the new parent of a changed
/// issue, or the new feature that a new task belongs to.
pub fn parent_row_of(fields: &RowFields) -> Option<&str> {
    match fields {
        RowFields::CreateIssue(fields) => match &fields.parent {
            Some(ParentRef::Row(key)) => Some(key.as_str()),
            _ => None,
        },
        RowFields::ModifyIssue(fields) => fields
            .changes
            .iter()
            .find(|c| c.field == "parent")
            .and_then(|c| c.after.get("row"))
            .and_then(serde_json::Value::as_str),
        RowFields::NewTask(fields) => fields.parent_row.as_deref(),
        _ => None,
    }
}

/// MPR-FR-MDEP: the key of the `create_milestone` row of the same proposal that
/// a row names as its milestone: the milestone of a new issue, or the new
/// milestone of a changed issue.
pub fn milestone_row_of(fields: &RowFields) -> Option<&str> {
    match fields {
        RowFields::CreateIssue(fields) => fields.milestone_row.as_deref(),
        RowFields::ModifyIssue(fields) => fields
            .changes
            .iter()
            .find(|c| c.field == "milestone")
            .and_then(|c| c.after.get("row"))
            .and_then(serde_json::Value::as_str),
        _ => None,
    }
}

/// MPR-FR-YCHW: the fields of a new issue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateIssueFields {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub issue_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<MilestoneRef>,
    /// MPR-FR-MDEP: the key of the `create_milestone` row of the proposal that
    /// gives the milestone. Never together with `milestone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone_row: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ParentRef>,
    #[serde(default)]
    pub labels: Vec<String>,
    /// MPR-FR-ZSCK: the release of a defect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    /// MPR-FR-ZSCK: `high`, `normal`, or `low`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// MPR-FR-ZSCK: the HLD feature ids that the issue delivers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hld: Option<Vec<String>>,
    /// MPR-FR-XTPU: the existing issue that the row takes into the plan, in
    /// place of a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<Box<TicketRef>>,
}

/// MPR-FR-GKOL: one changed field of a plan issue, as it was and as it would be.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RowChange {
    /// `title`, `body`, `type`, `milestone`, `parent`, `labels`, `close`,
    /// `status`, `release`, `priority`, `hld`; and for a milestone row `title`,
    /// `description`, `due`, `state`, `release` (MPR-FR-ZSCK).
    pub field: String,
    pub before: serde_json::Value,
    pub after: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<Vec<String>>,
    /// A close only: `completed` or `not_planned`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// MPR-FR-FBSH, MPR-FR-RTGH: the fields of a change to a plan issue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModifyIssueFields {
    pub number: PlanNumber,
    pub title: String,
    pub base_updated_at: String,
    pub changes: Vec<RowChange>,
}

/// MPR-FR-CMLR: the fields of a new milestone. `due` is `YYYY-MM-DD`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMilestoneFields {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// MPR-FR-ZSCK: the release of the milestone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
}

/// MPR-FR-MMLS, MPR-FR-MSTL: the fields of a change to a milestone. A change
/// has the field `title`, `description`, `due`, or `state`. `open_issues` and
/// `closed_issues` count the plan issues of the milestone at the proposal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModifyMilestoneFields {
    pub number: PlanNumber,
    pub title: String,
    pub base_updated_at: String,
    pub open_issues: u64,
    pub closed_issues: u64,
    pub changes: Vec<RowChange>,
}

/// MPR-FR-XPXP: the fields of a new task.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewTaskFields {
    pub name: String,
    pub body: String,
    /// PPT-FR-JCPZ: the plan item that the task belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<TaskItem>,
    /// MPR-FR-OUMM: the key of the row of the proposal that makes the feature.
    /// Never together with `item`.
    #[serde(default, rename = "parentRow", skip_serializing_if = "Option::is_none")]
    pub parent_row: Option<String>,
    /// MPR-FR-YQBK: what must merge before the task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<OrderRef>,
}

/// PPT-FR-JCPZ: a plan item with the name that it had at the proposal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub name: String,
    /// `feature`, `task`, or `defect`. Absent in a row stored before the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// MPR-FR-YQBK: one thing that must merge first: a row of the proposal, an
/// unpublished task, or a task or a defect of the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OrderRef {
    Row {
        row: String,
    },
    Task {
        #[serde(rename = "draft")]
        task: String,
        name: String,
    },
    Item {
        item: String,
        name: String,
    },
}

/// MPR-FR-GVOD: a change to one unpublished task. A change has the
/// field `name`, `body`, or `after`, whose values are lists of [`OrderRef`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModifyTaskFields {
    #[serde(rename = "draftId")]
    pub task_id: String,
    pub name: String,
    pub item: TaskItem,
    pub changes: Vec<RowChange>,
}

/// MPR-FR-GVOD: the drop of one unpublished task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropTaskFields {
    #[serde(rename = "draftId")]
    pub task_id: String,
    pub name: String,
    pub item: TaskItem,
}

/// The fields of a row, by kind. On the wire the kind is the `kind` of the row
/// and the fields are its `fields`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "fields", rename_all = "snake_case")]
pub enum RowFields {
    CreateIssue(CreateIssueFields),
    ModifyIssue(ModifyIssueFields),
    CreateMilestone(CreateMilestoneFields),
    ModifyMilestone(ModifyMilestoneFields),
    #[serde(rename = "new_draft")]
    NewTask(NewTaskFields),
    #[serde(rename = "modify_draft")]
    ModifyTask(ModifyTaskFields),
    #[serde(rename = "drop_draft")]
    DropTask(DropTaskFields),
}

/// MPR-FR-TQVZ: one row of a proposal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPlanRow {
    pub key: String,
    #[serde(flatten)]
    pub fields: RowFields,
    pub state: RowState,
    /// Computed at each read. Never stored.
    #[serde(default)]
    pub blocked_by: Option<RowBlock>,
    #[serde(default)]
    pub error: Option<RowError>,
    #[serde(default)]
    pub result: Option<RowResult>,
    /// MPR-FR-TVOR: what the attempts of the row wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<RowProgress>,
}

/// MPR-FR-XWDC: what the author reads on the card of a proposal beside its rows.
/// A proposal that an older build recorded has neither text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalNotes {
    /// What the author decided before the proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided: Option<String>,
    /// What the work touches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touches: Option<String>,
}

/// MPR-FR-TQVZ: one batch of rows that belongs to one comment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPlanProposal {
    pub id: String,
    pub discussion_id: String,
    /// MPR-FR-MNTY: the kind of the delivery source at the recording.
    #[serde(default)]
    pub source: PlanSource,
    /// MPR-FR-RVRN: the owner of the discussion. `None` for a Map thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<super::owner::ProposalOwner>,
    pub comment_id: String,
    pub created_at: String,
    /// MPR-FR-QIJF: when the module asked the agent to propose the failed rows
    /// again (RFC 3339). `None` where it did not ask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reprepare_requested_at: Option<String>,
    /// MPR-FR-LDJH: when the module gave the agent its follow-up turn
    /// (RFC 3339). `None` where it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up_requested_at: Option<String>,
    #[serde(flatten)]
    pub notes: ProposalNotes,
    pub rows: Vec<MapPlanRow>,
}

impl MapPlanRow {
    /// The title of the issue of the row, or the name of its task.
    pub fn title(&self) -> &str {
        match &self.fields {
            RowFields::CreateIssue(fields) => &fields.title,
            RowFields::ModifyIssue(fields) => &fields.title,
            RowFields::CreateMilestone(fields) => &fields.title,
            RowFields::ModifyMilestone(fields) => &fields.title,
            RowFields::NewTask(fields) => &fields.name,
            RowFields::ModifyTask(fields) => &fields.name,
            RowFields::DropTask(fields) => &fields.name,
        }
    }
}

/// MPR contract: a typed error of a plan proposal operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapPlanError {
    pub code: String,
    pub message: String,
}

/// PPT-FR-UZEK, PPT-FR-CXFG: the one comment that the recording appends beside
/// the proposal, in the same step (MPR-FR-RVRN).
#[derive(Clone, Debug)]
pub struct ProposalComment {
    pub body: String,
    pub author: Participant,
    pub spoken_original: Option<String>,
}
