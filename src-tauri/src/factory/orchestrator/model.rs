//! The shapes of the orchestrator contract surface (`FOR-factory-orchestrator.md`
//! "Contract surface"). They serialize in the shapes of `src/types/factory.ts`.

use serde::{Deserialize, Serialize};

use crate::factory::hld::TaskText;
use crate::factory::merge_rule::model::{MergeState, MergedBy};
use crate::flow_overlap::Overlap;
use crate::flow_validation::model::Priority;
use crate::project_settings::factory_settings::{
    AutonomyLevel, FeatureMergeRule, ItemAutonomy, MergeRule, ShelfEntry,
};

/// FOR-FR-LPTX: the approval state of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    Proposed,
    Approved,
    ScopeChanged,
}

/// FOR-FR-BUXI: the status of an item that is not a milestone or an epic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    NotApproved,
    #[serde(rename = "no_text", alias = "no_change_request")]
    NoTaskText,
    /// FOR-FR-RUMU: the item, or a container of it, is on the shelf.
    Shelved,
    Waiting,
    Ready,
    Held,
    Running,
    AwaitingAuthor,
    Failed,
    AwaitingMerge,
    Merged,
    Dropped,
}

impl ItemStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotApproved => "not_approved",
            Self::NoTaskText => "no_text",
            Self::Shelved => "shelved",
            Self::Waiting => "waiting",
            Self::Ready => "ready",
            Self::Held => "held",
            Self::Running => "running",
            Self::AwaitingAuthor => "awaiting_author",
            Self::Failed => "failed",
            Self::AwaitingMerge => "awaiting_merge",
            Self::Merged => "merged",
            Self::Dropped => "dropped",
        }
    }

    /// Whether `word` is the word of a status.
    pub fn is_word(word: &str) -> bool {
        serde_json::from_value::<ItemStatus>(word.into()).is_ok()
    }

    /// FOR-FR-WXPU, FOR-FR-RGWB: a status that ends a wait or a hold.
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Merged | Self::Dropped)
    }
}

/// The kind of an item that has a status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactoryItemKind {
    Feature,
    Task,
    Defect,
    /// FOR-FR-VSBY: an item with no plan item.
    Adhoc,
}

/// FOR-FR-KNKB: the agent profile override of each role, or `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemProfiles {
    #[serde(default)]
    pub implementation: Option<String>,
    #[serde(default)]
    pub review: Option<String>,
}

/// FOR-FR-KNKB: the two roles whose profile an item overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileRole {
    Implementation,
    Review,
}

/// FOR-FR-YIZH: the phase of a run: its work turn, its review, or its proof
/// of delivery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunPhase {
    #[default]
    Work,
    Review,
    Proof,
}

/// FOR-FR-YIZH: the proof state of `POD-proof-of-delivery.md` that the item
/// shows: the page is saved, or the step ended with no page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofMark {
    Attached,
    Missing,
}

/// FOR-FR-YIZH: the latest run of a task or a defect.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestRun {
    pub run_id: String,
    pub state: crate::graduation::GraduationRunState,
    pub pass: u32,
    pub phase: RunPhase,
    pub proof: Option<ProofMark>,
    /// FOR-FR-YIZH: the state of the pull request of the run, or `None`.
    pub pull_request: Option<crate::graduation::PullRequestState>,
}

/// FOR-FR-PQUQ: an open issue outside the plan that an item waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ExternalWait {
    pub title: String,
    pub url: String,
}

/// FOR contract surface `FactoryItem`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactoryItem {
    pub item_id: String,
    pub kind: FactoryItemKind,
    /// FOR-FR-VSBY: the name of an ad-hoc item; `None` for a plan item.
    pub name: Option<String>,
    pub approval: ApprovalState,
    pub approved_at: Option<String>,
    pub task_text: Option<TaskText>,
    pub task_branch: Option<String>,
    pub runs: Vec<String>,
    pub status: ItemStatus,
    pub waits_on: Vec<String>,
    /// FOR-FR-PQUQ: the open external blockers of the item and its containers.
    pub external_waits: Vec<ExternalWait>,
    /// FOR-FR-PQUQ: the tracker gives the item or a container of it the Blocked
    /// status.
    pub blocked_on_tracker: bool,
    pub held_for: Vec<String>,
    /// FOR-FR-SDCO: who holds a `held` item.
    pub held_by: Option<HeldBy>,
    /// FOR-FR-HLXI: only a free slot is missing for the start of the item.
    pub waits_for_slot: bool,
    /// FOR-FR-HLXI, FOR-FR-FJZW: the author started the item already.
    pub start_accepted: bool,
    /// FOR-FR-GCCA: the author discarded the work of the item, so no level
    /// starts it again.
    pub waits_after_discard: bool,
    pub hld: Vec<String>,
    /// HLI-FR-RIGY: the names of the HLD parts that the item links.
    pub linked: Vec<String>,
    pub off_hld: bool,
    /// FOR-FR-DQWM: the item is delivered outside the Factory.
    pub delivered_outside: bool,
    pub level: AutonomyLevel,
    pub profiles: ItemProfiles,
    /// FOR-FR-YIZH: `None` for a feature and for an item with no run.
    pub latest_run: Option<LatestRun>,
    /// FMR-FR-FWGM: `None` where the item does not await its merge.
    pub merge: Option<MergeState>,
    /// FMR-FR-HXTN: who merged it through the application, else `None`.
    pub merged_by: Option<MergedBy>,
}

impl FactoryItem {
    /// FOR-FR-KOML, FOR-FR-GCCA, FOR-FR-FJZW: the orchestrator starts the item
    /// by itself once it is `ready`.
    pub fn starts_by_itself(&self) -> bool {
        self.start_accepted || (self.level == AutonomyLevel::NextGate && !self.waits_after_discard)
    }

    /// DIB-FR-RRRB: a `ready` item that only the author starts.
    pub fn needs_author_start(&self) -> bool {
        self.status == ItemStatus::Ready && !self.starts_by_itself()
    }
}

/// FOR-FR-QJMR: who paused new runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    Author,
    Agent,
    CostGate,
    Failure,
}

impl PauseReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Agent => "agent",
            Self::CostGate => "cost_gate",
            Self::Failure => "failure",
        }
    }
}

/// FOR-FR-QJMR: the pause, with its reason and its instant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactoryPause {
    pub reason: PauseReason,
    pub at: String,
}

/// FOR-FR-NZVU: the role slots, each resolved to an agent id or `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRoles {
    pub planning: Option<String>,
    pub floor: Option<String>,
    pub reconcile: Option<String>,
    pub architecture: Option<String>,
}

/// FOR-FR-BBHQ: one step of a queue change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum QueueStep {
    AddEdge {
        from: String,
        to: String,
    },
    RemoveEdge {
        from: String,
        to: String,
    },
    /// FOR-FR-PQUQ: an issue outside the plan, by its address.
    AddExternalBlocker {
        item_id: String,
        url: String,
    },
    RemoveExternalBlocker {
        item_id: String,
        url: String,
    },
    SetPriority {
        item_id: String,
        priority: Priority,
    },
    SetRelease {
        item_id: String,
        release: Option<String>,
    },
    Move {
        item_id: String,
        container_id: String,
    },
}

impl QueueStep {
    /// The name of the step for a log record.
    pub fn name(&self) -> &'static str {
        match self {
            Self::AddEdge { .. } => "add_edge",
            Self::RemoveEdge { .. } => "remove_edge",
            Self::AddExternalBlocker { .. } => "add_external_blocker",
            Self::RemoveExternalBlocker { .. } => "remove_external_blocker",
            Self::SetPriority { .. } => "set_priority",
            Self::SetRelease { .. } => "set_release",
            Self::Move { .. } => "move",
        }
    }

    /// The plan items that the step names.
    pub fn item_ids(&self) -> Vec<&str> {
        match self {
            Self::AddEdge { from, to } | Self::RemoveEdge { from, to } => vec![from, to],
            Self::SetPriority { item_id, .. }
            | Self::SetRelease { item_id, .. }
            | Self::AddExternalBlocker { item_id, .. }
            | Self::RemoveExternalBlocker { item_id, .. } => vec![item_id],
            Self::Move { item_id, container_id } => vec![item_id, container_id],
        }
    }
}

/// FOR-FR-BBHQ: the steps of a queue change, applied in list order.
pub type QueueChange = Vec<QueueStep>;

/// FOR-FR-STSU: a queue proposal of an agent that waits for a decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueProposal {
    pub id: String,
    pub change: QueueChange,
    pub agent_id: String,
    pub comment_ref: String,
    pub plan_revision: String,
    pub at: String,
}

/// FOR-FR-QLXC: what the author decided about a queue proposal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecidedProposal {
    pub id: String,
    pub comment_ref: String,
    pub accepted: bool,
}

/// FOR contract surface: the autonomy part of `FactoryState`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutonomyView {
    pub project: AutonomyLevel,
    pub items: Vec<ItemAutonomy>,
}

/// FMR-FR-LXII: the merge rules as a surface reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeRuleView {
    pub project: MergeRule,
    pub features: Vec<FeatureMergeRule>,
}

/// FOR contract surface `FactoryState`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactoryState {
    pub plan_revision: String,
    pub autonomy: AutonomyView,
    pub merge_rule: MergeRuleView,
    /// FOR-FR-YVJQ.
    pub shelf: Vec<ShelfEntry>,
    /// FOR-FR-TNRU: each Go that is not complete.
    pub gos: Vec<super::go::model::GoView>,
    pub paused: Option<FactoryPause>,
    pub items: Vec<FactoryItem>,
    pub order: Vec<String>,
    pub queue_proposals: Vec<QueueProposal>,
    /// FOR-FR-OBVS.
    pub unpublished: Vec<UnpublishedView>,
    pub roles: ResolvedRoles,
}

/// FOR-FR-OBVS: one unpublished task, as a surface reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpublishedView {
    pub feature_id: String,
    pub task_id: String,
    pub after: Vec<String>,
    /// The task, where it exists already (FOR-FR-JWAH).
    pub item_id: Option<String>,
}

impl UnpublishedView {
    pub fn of(record: &super::store::UnpublishedTask) -> Self {
        UnpublishedView {
            feature_id: record.feature_id.clone(),
            task_id: record.task_id.clone(),
            after: record.after.clone(),
            item_id: record.item_id.clone(),
        }
    }
}

/// FOR contract surface `TaskOrder`: the order that the author
/// confirmed for one task.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOrder {
    pub task_id: String,
    #[serde(default)]
    pub after: Vec<String>,
}

/// FOR contract surface `FeatureTasksAnswer`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureTasksAnswer {
    pub tasks: Vec<FeatureTask>,
    pub complete: bool,
    pub error: Option<FeatureTasksError>,
    /// FOR-FR-AXWL: the first status that GitHub did not take.
    pub status_error: Option<crate::factory::FactoryError>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureTask {
    pub task_id: String,
    pub item_id: Option<String>,
}

/// FOR-FR-JWAH: the failure that stopped the action. `task_id` names the
/// task where the failure is about one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureTasksError {
    pub code: String,
    pub message: String,
    pub task_id: Option<String>,
}

/// FOR-FR-MSQP: the scope of an autonomy level.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum AutonomyScope {
    Project,
    Item { item_id: String },
}

/// FOR-FR-QZJR, FOR-FR-SDCO: who holds an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldBy {
    #[default]
    Author,
    Maintainer,
}

/// FOR-FR-RGWB, FOR-FR-QZJR: one hold of an item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hold {
    pub item_id: String,
    pub until: Vec<String>,
    /// A command of the author cannot name another holder: the start sets it.
    #[serde(default)]
    pub by: HeldBy,
}

/// One refused item of a start, with its reason.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refused {
    pub item_id: String,
    pub reason: String,
}

/// FOR contract surface `StartResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartResult {
    pub started: Vec<String>,
    /// FOR-FR-FJZW: the items whose start is accepted and waits for a slot.
    pub queued: Vec<String>,
    pub held: Vec<String>,
    pub refused: Vec<Refused>,
}

/// FOR contract surface `QueuePreview`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuePreview {
    pub order: Vec<String>,
    /// FOR-FR-TNQM: every overlap of the plan after the change.
    pub overlaps: Vec<Overlap>,
    pub added_overlaps: Vec<Overlap>,
    pub removed_overlaps: Vec<Overlap>,
    pub approvals_reset: Vec<String>,
}

/// FOR-FR-JNZO: the decision on a queue proposal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalDecision {
    Accept,
    Reject,
}

/// FOR-FR-EXVF: where the stories of a feature live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StoriesSource {
    File,
    Issue,
}

/// FOR contract surface `FeatureStories`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureStories {
    pub text: String,
    pub source: StoriesSource,
    pub path: Option<String>,
}
