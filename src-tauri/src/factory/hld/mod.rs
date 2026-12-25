//! `HLI-hld-index.md`: the HLD index. It reads the HLD files of a project,
//! finds the features in them, traces each feature to the plan items that
//! cite it, and keeps the gap analysis. The index is derived on each call, so
//! it never disagrees with the files on disk. A gap changes nothing in the plan
//! or in the Factory state (HLI-FR-VICT).
//!
//! The approvals, the recorded HLD hashes, the statuses, and the task records
//! are the orchestrator's (`FOR-factory-orchestrator.md`). The trace and the
//! gap analysis read them through [`FactoryFacts`]. Until the orchestrator
//! state exists, [`PlanFacts`] answers from the plan alone.

pub mod analysis;
pub mod assign;
pub mod index;
pub mod ops;
pub mod parse;
pub mod specs;
pub mod watch;

use serde::{Deserialize, Serialize};

use crate::flow_delivery::ItemDeliveryState;
use crate::graduation::GraduationRunState;

/// HLI-FR-LDDU: `"hld index changed"`, payload `{}`.
pub const HLD_INDEX_CHANGED: &str = "hld-index-changed";

/// HLI-FR-MNWL: the HLD file where the setting is unset.
pub const DEFAULT_HLD_PATH: &str = "docs/HLD.md";

/// HLI contract surface: one feature of an HLD file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFeature {
    pub id: String,
    pub title: String,
    pub capability: Option<String>,
    pub line: usize,
    pub text_hash: String,
}

/// HLI contract surface: one HLD file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldFile {
    pub path: String,
    pub component: Option<String>,
    pub missing: bool,
    pub features: Vec<HldFeature>,
}

/// HLI-FR-KXUJ: a later occurrence of a feature ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldDuplicate {
    pub id: String,
    pub path: String,
    pub line: usize,
}

/// HLI contract surface `HldIndex`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HldIndex {
    pub files: Vec<HldFile>,
    pub duplicates: Vec<HldDuplicate>,
}

impl HldIndex {
    /// The feature `id` with the path of its file, or `None`.
    pub fn feature(&self, id: &str) -> Option<(&HldFile, &HldFeature)> {
        self.files.iter().find_map(|f| f.features.iter().find(|x| x.id == id).map(|x| (f, x)))
    }

    /// Every feature in the order of the files, then in line order.
    pub fn features(&self) -> impl Iterator<Item = &HldFeature> {
        self.files.iter().flat_map(|f| f.features.iter())
    }

    pub fn feature_count(&self) -> usize {
        self.files.iter().map(|f| f.features.len()).sum()
    }
}

/// FOR-FR-VZGN: the change request of a task or a defect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ChangeRequestRef {
    Draft { draft_id: String },
    Openspec { change: String },
}

/// One run of an item, with its state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRun {
    pub run_id: String,
    pub state: GraduationRunState,
}

/// What the trace and the gap analysis read from the Factory state of
/// `FOR-factory-orchestrator.md`. The orchestrator fills it; [`PlanFacts`]
/// answers from the plan alone until then.
pub trait FactoryFacts {
    /// FOR-FR-BUXI: the status of the item, or `None` where the Factory has
    /// no status for it.
    fn status(&self, item_id: &str) -> Option<String>;

    /// FOR-FR-VZGN: the change request of a task or a defect.
    fn change_request(&self, item: &ItemDeliveryState) -> Option<ChangeRequestRef>;

    /// FOR-FR-BIPY: each run of the item, in start order, with its state.
    fn runs(&self, item: &ItemDeliveryState) -> Vec<ItemRun>;

    /// FOR-FR-BIPY: the merge commit of a merged task.
    fn merge_commit(&self, item_id: &str) -> Option<String>;

    /// FOR-FR-NYEM, FOR-FR-ZNDW: the latest text hash recorded for the
    /// feature `feature_id` by the approval or the review of the item.
    fn recorded_hash(&self, item_id: &str, feature_id: &str) -> Option<String>;
}

/// The facts of a project with no Factory state: the change request is the
/// draft link of the plan (FDL-FR-TTZZ), the runs are the most recent run of
/// that draft, and no status, commit, or recorded hash exists.
pub struct PlanFacts;

impl FactoryFacts for PlanFacts {
    fn status(&self, _item_id: &str) -> Option<String> {
        None
    }

    fn change_request(&self, item: &ItemDeliveryState) -> Option<ChangeRequestRef> {
        item.draft.as_ref().map(|d| ChangeRequestRef::Draft { draft_id: d.id.clone() })
    }

    fn runs(&self, item: &ItemDeliveryState) -> Vec<ItemRun> {
        item.run.iter().map(|r| ItemRun { run_id: r.run_id.clone(), state: r.state }).collect()
    }

    fn merge_commit(&self, _item_id: &str) -> Option<String> {
        None
    }

    fn recorded_hash(&self, _item_id: &str, _feature_id: &str) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests_analysis;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_parse;
#[cfg(test)]
mod tests_specs;
