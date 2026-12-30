//! FBR contract surface: the shapes of the brief. They serialize in the shapes
//! of `src/types/factoryBrief.ts`.

use serde::{Deserialize, Serialize};

use crate::factory::inbox::model::InboxItem;
use crate::factory::orchestrator::model::{ExternalWait, ItemStatus, LatestRun};
use crate::project_settings::factory_settings::ShelfEntry;

/// FBR-FR-DFDH: one item whose status changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub item_id: String,
    /// `None` for an item that entered the plan.
    pub before: Option<ItemStatus>,
    pub after: ItemStatus,
    pub at: String,
}

/// FBR-FR-YVOR.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub item_id: String,
    pub latest_run: Option<LatestRun>,
}

/// FBR-FR-KPHD: the count of inbox items of each group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct WaitCounts {
    pub blocks_work: usize,
    pub approvals: usize,
    pub merges: usize,
}

/// FBR-FR-KPHD.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Waits {
    pub counts: WaitCounts,
    pub first: Vec<InboxItem>,
}

/// FBR-FR-UPPV: what an item waits for in the end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum RootBlocker {
    Item { item_id: String, status: ItemStatus },
    External(ExternalWait),
    TrackerStatus { item_id: String },
}

/// FBR-FR-UPPV.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stuck {
    pub item_id: String,
    pub root: RootBlocker,
}

/// FBR-FR-PBHB: what the author can do with an item next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NextReason {
    Start,
    Go,
    Plan,
}

/// FBR-FR-PBHB.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Next {
    pub item_id: String,
    pub reason: NextReason,
    pub in_focus: bool,
}

/// FBR-FR-RGAH, FBR-FR-GZBG: one commit of the default branch that no task
/// made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutsideMerge {
    pub commit: String,
    pub title: String,
    pub at: String,
    pub pull_request: Option<u64>,
    pub feature_ids: Vec<String>,
}

/// FBR-FR-HWAJ: a feature with tasks that are not in the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSet {
    pub item_id: String,
    pub count: usize,
}

/// FBR-FR-HWAJ: an unread warning of a run agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteRef {
    pub run_id: String,
    pub note_id: String,
    pub item_id: String,
}

/// FBR-FR-HWAJ.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminders {
    pub unplanned: usize,
    pub changed_since_planned: usize,
    pub off_hld_specifications: usize,
    pub change_sets: Vec<ChangeSet>,
    pub notes: Vec<NoteRef>,
    pub shelf_due: Vec<ShelfEntry>,
    /// FBR-FR-MWKJ: the features that are delivered and whose ticket is open.
    pub features_to_close: Vec<String>,
}

/// FBR-FR-KWYU: an unset role slot, and the agent that answers it now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsetSlot {
    pub slot: &'static str,
    pub agent_id: Option<String>,
}

/// FBR-FR-PBDD: one plan item of the focus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusItem {
    pub item_id: String,
    pub finished: bool,
}

/// FBR-FR-BJEJ, FBR-FR-PBDD.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FocusView {
    pub text: String,
    pub items: Vec<FocusItem>,
}

/// FBR-FR-LIII: a focus that an agent proposes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusProposal {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub item_ids: Vec<String>,
    pub agent_id: String,
    pub comment_ref: String,
    pub at: String,
}

/// FBR contract surface `FactoryBrief`. A part whose source cannot be read is
/// `None` (FBR-FR-UENR).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactoryBrief {
    pub since: String,
    pub focus: Option<FocusView>,
    pub focus_proposal: Option<FocusProposal>,
    pub changed: Option<Vec<Changed>>,
    pub running: Vec<Running>,
    pub waits: Waits,
    pub stuck: Vec<Stuck>,
    pub next: Vec<Next>,
    pub outside: Option<Vec<OutsideMerge>>,
    /// FBR-FR-VNVS: the actions of the Maintainer, newest first.
    pub maintainer: Option<Vec<crate::factory::maintainer::model::MaintainerAction>>,
    pub reminders: Option<Reminders>,
    pub setup: Vec<UnsetSlot>,
}
