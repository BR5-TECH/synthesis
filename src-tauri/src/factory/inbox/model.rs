//! The decision inbox (`DIB-decision-inbox.md`): the shape of an inbox item,
//! the facts the list is derived from, and the pure derivation of the list
//! (DIB-FR-RPGJ). The list stores nothing and writes nothing.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::factory::brief::model::FocusProposal;
use crate::factory::merge_rule::model::MergeState;
use crate::factory::orchestrator::go::model::{GoScope, PackageKind};
use crate::factory::orchestrator::model::{FactoryItem, FactoryPause, QueueProposal};
use crate::factory::orchestrator::status::RunFact;
use crate::factory::orchestrator::store::{StateFile, UnpublishedTask};
use crate::factory::spend::model::SpendScope;
use crate::flow_validation::model::FlowDocument;

use super::adapters::AdapterInputs;
use super::assemble::{assemble, Reads};

/// DIB contract surface: the kind of an inbox item, in the order of
/// DIB-FR-WQQN.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxKind {
    RunQuestion,
    FailedRun,
    CostGate,
    RequestQuestion,
    Go,
    HldHunk,
    QueueProposal,
    FocusProposal,
    FollowUp,
    Conflict,
    Drift,
    Merge,
}

impl InboxKind {
    /// Each kind, in the order of DIB-FR-WQQN.
    pub const ALL: [InboxKind; 12] = [
        Self::RunQuestion,
        Self::FailedRun,
        Self::CostGate,
        Self::RequestQuestion,
        Self::Go,
        Self::HldHunk,
        Self::QueueProposal,
        Self::FocusProposal,
        Self::FollowUp,
        Self::Conflict,
        Self::Drift,
        Self::Merge,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RunQuestion => "run_question",
            Self::FailedRun => "failed_run",
            Self::CostGate => "cost_gate",
            Self::RequestQuestion => "request_question",
            Self::Go => "go",
            Self::HldHunk => "hld_hunk",
            Self::QueueProposal => "queue_proposal",
            Self::FocusProposal => "focus_proposal",
            Self::FollowUp => "follow_up",
            Self::Conflict => "conflict",
            Self::Drift => "drift",
            Self::Merge => "merge",
        }
    }

    /// DIB-FR-JBAS: the group of the kind.
    pub fn group(self) -> InboxGroup {
        match self {
            Self::RunQuestion | Self::FailedRun | Self::CostGate => InboxGroup::BlocksWork,
            Self::RequestQuestion
            | Self::Go
            | Self::HldHunk
            | Self::QueueProposal
            | Self::FocusProposal
            | Self::FollowUp
            | Self::Conflict
            | Self::Drift => InboxGroup::Approvals,
            Self::Merge => InboxGroup::Merges,
        }
    }
}

/// DIB-FR-JBAS: the groups, in list order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxGroup {
    BlocksWork,
    Approvals,
    Merges,
}

/// DIB-FR-WLAM: what a go item waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoEntry {
    pub scope: GoScope,
    /// The items to approve.
    pub approves: Vec<String>,
    /// The items that can start.
    pub starts: Vec<String>,
    /// The count of the tasks that are not in the plan.
    pub without_task: usize,
    /// DIB-FR-LREH: what a package makes. `None` for work of the plan.
    pub makes: Option<PackageKind>,
    /// INB-FR-PJWW: the number of the ticket that the package takes into the plan.
    pub ticket: Option<u64>,
}

/// DIB-FR-HYGC: the request that a request question item is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestEntry {
    pub id: String,
    pub discussion_id: String,
    /// The count of the questions that wait.
    pub questions: usize,
}

/// DIB-FR-QWEN: the conflicts of the `synthesis` branch that wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictEntry {
    pub open: usize,
    /// Those with an answer of the default agent.
    pub suggested: usize,
}

/// DIB-FR-QWEN: what the adapter reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingConflicts {
    pub entry: ConflictEntry,
    /// The other persons, each one time.
    pub names: Vec<String>,
    pub since: String,
}

/// DIB-FR-UZID: what waits in one drift check, in counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftEntry {
    #[serde(flatten)]
    pub open: crate::factory::drift::model::OpenCounts,
    pub to_plan: usize,
}

/// DIB-FR-UZID: what the adapter reads of one check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingDrift {
    pub check_id: String,
    /// The request of the check.
    pub title: String,
    pub entry: DriftEntry,
    pub since: String,
}

/// DIB-FR-ZAAZ: the recommended answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendedAnswer {
    Accept,
    Dismiss,
}

/// DIB-FR-ZAAZ: the recommended answer, with its reason in one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Recommendation {
    pub answer: RecommendedAnswer,
    pub reason: String,
    /// DIB-FR-MBPG: what the author saw, as a hash. A change of the item gives
    /// another one.
    pub basis: String,
}

/// DIB-FR-XORQ: what a rejection of the item does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rejection {
    /// The count of the tasks that it archives.
    pub archives: usize,
    /// The count of the plan items that it puts on the shelf.
    pub shelves: usize,
    /// What the author saw, as a hash.
    pub basis: String,
    #[serde(skip)]
    pub of: Rejected,
}

/// DIB-FR-TIMG, DIB-FR-AHJO: what a rejection takes away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// The proposal that `proposal_ref` names.
    Proposal,
    /// The rows of the plan proposal, by their keys.
    Rows(Vec<String>),
    /// Work of the plan.
    Work { archive: Vec<String>, shelve: Vec<String> },
}

/// DIB contract surface: the source of a proposal item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProposalRef {
    pub kind: &'static str,
    pub id: String,
    /// INB-FR-LFYP: the discussion that holds a plan proposal.
    #[serde(rename = "discussionId", skip_serializing_if = "Option::is_none")]
    pub discussion_id: Option<String>,
}

impl ProposalRef {
    /// A reference whose list needs no discussion.
    pub fn new(kind: &'static str, id: &str) -> Self {
        Self { kind, id: id.to_string(), discussion_id: None }
    }
}

/// DIB contract surface `InboxItem`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: String,
    pub kind: InboxKind,
    pub group: InboxGroup,
    pub title: String,
    pub item_id: Option<String>,
    pub item_ids: Vec<String>,
    pub feature_ids: Vec<String>,
    pub run_id: Option<String>,
    pub proposal_ref: Option<ProposalRef>,
    /// DIB-FR-HYGC, DIB-FR-LREH: the name of the source of a request.
    pub from: Option<String>,
    /// DIB-FR-HYGC: on a request question item alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<RequestEntry>,
    /// DIB-FR-QWEN: on a conflict item alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictEntry>,
    /// DIB-FR-UZID: on a drift item alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drift: Option<DriftEntry>,
    pub asked_by: Option<String>,
    pub waiting_count: usize,
    /// DIB-FR-VRDP: RFC 3339 UTC while the agent of a run question waits for
    /// the answer, else `null`.
    pub live_until: Option<String>,
    pub since: String,
    /// DIB-FR-OVFP: on a merge item alone, the verdict of the last review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_verdict: Option<String>,
    /// DIB-FR-OVFP: on a merge item alone, the count of review verdicts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_count: Option<u32>,
    /// DIB-FR-OVFP / POD-FR-IRCO: on a merge item alone, whether the proof of
    /// delivery is saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof_attached: Option<bool>,
    /// DIB-FR-OVFP: on a merge item alone, the state of the pull request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pull_request_state: Option<crate::graduation::PullRequestState>,
    /// DIB-FR-WLAM: on a go item alone. `None` for the rows of a plan proposal
    /// that are in no package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub go: Option<GoEntry>,
    /// DIB-FR-OVFP: on a merge item alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<MergeState>,
    /// DIB-FR-ZAAZ, DIB-FR-DWWK.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<Recommendation>,
    /// DIB-FR-XORQ: `None` where the author can not reject the item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reject: Option<Rejection>,
}

/// The rows of a plan proposal that wait and that one item is about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WaitingRows {
    pub keys: Vec<String>,
    /// The rows with their fields, as a text.
    pub basis: String,
    /// DIB-FR-NPYY: why the work of each row is over, where it is.
    pub over: Option<String>,
}

/// DIB-FR-OSKZ: a package of a plan proposal that holds a waiting row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageFact {
    pub row_key: String,
    /// DIB-FR-FSBB: the title of the feature row.
    pub title: String,
    pub feature_ids: Vec<String>,
    /// The count of its tasks that are not in the plan.
    pub changes: usize,
    pub makes: Option<PackageKind>,
    /// INB-FR-PJWW: the number of the ticket that the package takes into the plan.
    pub ticket: Option<u64>,
    pub waiting: WaitingRows,
}

/// DIB-FR-OSKZ, DIB-FR-UJNE: a plan proposal of `MPR-map-plan-proposals.md`
/// that holds a waiting row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanProposalFact {
    pub id: String,
    pub discussion_id: String,
    pub created_at: String,
    pub packages: Vec<PackageFact>,
    /// The title of the first waiting row outside each package, where one is.
    pub loose: Option<(String, WaitingRows)>,
    /// DIB-FR-LREH: the name of the source of the request that it answers.
    pub from: Option<String>,
}

/// DIB-FR-EIXK: a proposal to an HLD file that holds hunks that wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HunkFact {
    pub proposal_id: String,
    pub path: String,
    pub waiting: u32,
    /// The hunks that the author holds for a discussion.
    pub discussing: u32,
    pub created_at: String,
    /// DIB-FR-ZAAZ: why the agent proposes it.
    pub reason: String,
    /// The hunks that wait, with their revisions.
    pub basis: String,
}

/// Everything the list is derived from.
pub struct InboxInputs<'a> {
    pub document: &'a FlowDocument,
    pub items: &'a [FactoryItem],
    pub store: &'a StateFile,
    pub runs: &'a HashMap<String, RunFact>,
    pub pause: Option<&'a FactoryPause>,
    pub reached: &'a [SpendScope],
    pub plan_proposals: &'a [PlanProposalFact],
    pub hunks: &'a [HunkFact],
    pub queue_proposals: &'a [QueueProposal],
    /// DIB-FR-HEOW.
    pub focus_proposal: Option<&'a FocusProposal>,
    /// DIB-FR-WQQN: the items of the focus.
    pub focus_items: &'a [String],
    /// DIB-FR-OSKZ: the unpublished tasks (FOR-FR-OBVS).
    pub unpublished: &'a [UnpublishedTask],
    /// DIB-FR-FSBB: the instant of each task, by its id.
    pub task_instants: &'a HashMap<String, String>,
    /// DIB-FR-HNCP: the ids of the archived tasks.
    pub archived_tasks: &'a [String],
    /// DIB-FR-ZAAZ: the titles of the open plan items and of the active tasks.
    pub open_titles: &'a [String],
    /// The instant of the call, for an item that has no instant of its own.
    pub now: &'a str,
}

/// DIB-FR-RPGJ, DIB-FR-YAIQ, DIB-FR-WQQN, DIB-FR-SHUT: the inbox, in list
/// order: the union of the items of the inbound adapters. Each source reads,
/// no run holds an open tool-form escalation, and no run record holds a note
/// or a follow-up.
pub fn derive(inputs: &InboxInputs<'_>) -> Vec<InboxItem> {
    let live = HashMap::new();
    let entries = HashMap::new();
    let sources = AdapterInputs {
        base: inputs,
        live_questions: &live,
        run_entries: &entries,
        waiting_requests: &[],
        conflicts: None,
        drift: &[],
    };
    assemble(&sources, &Reads::default()).items
}
