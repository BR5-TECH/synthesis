//! `HLI-hld-index.md`: the HLD index. It reads the HLD files of a project,
//! finds the parts in them, resolves the link of each ticket, traces each part
//! to the plan items that link it, and keeps the gap analysis. The index is
//! derived on each call, so it never disagrees with the files on disk. A gap
//! changes nothing in the plan or in the Factory state (HLI-FR-VICT).
//!
//! The approvals, the recorded HLD hashes, the statuses, and the task records
//! are the orchestrator's (`FOR-factory-orchestrator.md`). The trace and the
//! gap analysis read them through [`FactoryFacts`]. Until the orchestrator
//! state exists, [`PlanFacts`] answers from the plan alone.

pub mod analysis;
pub mod convert;
pub mod convert_apply;
pub mod index;
pub mod item_links;
pub mod links;
pub mod ops;
pub mod parse;
pub mod report;
pub mod specs;
pub mod store;
pub mod watch;

use serde::{Deserialize, Serialize};

use crate::flow_delivery::ItemDeliveryState;
use crate::graduation::GraduationRunState;

/// HLI-FR-LDDU: `"hld index changed"`, payload `{}`.
pub const HLD_INDEX_CHANGED: &str = "hld-index-changed";

/// HLI-FR-MNWL: the HLD file where the setting is unset.
pub const DEFAULT_HLD_PATH: &str = "docs/HLD.md";

pub use index::{HldDuplicate, HldFile, HldIndex, HldPart};

/// FOR-FR-VZGN: the text of a task or a defect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum TaskText {
    Task { task_id: String },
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

    /// FOR-FR-VZGN: the text of a task or a defect.
    fn task_text(&self, item: &ItemDeliveryState) -> Option<TaskText>;

    /// FOR-FR-BIPY: each run of the item, in start order, with its state.
    fn runs(&self, item: &ItemDeliveryState) -> Vec<ItemRun>;

    /// FOR-FR-BIPY: the merge commit of a merged task.
    fn merge_commit(&self, item_id: &str) -> Option<String>;

    /// FOR-FR-NYEM, FOR-FR-ZNDW: the latest text hash recorded for the part
    /// `part` by the approval or the review of the item.
    fn recorded_hash(&self, item_id: &str, part: &str) -> Option<String>;
}

/// The facts of a project with no Factory state: the text is the
/// task link of the plan (FDL-FR-TTZZ), the runs are the most recent run of
/// that task, and no status, commit, or recorded hash exists.
pub struct PlanFacts;

impl FactoryFacts for PlanFacts {
    fn status(&self, _item_id: &str) -> Option<String> {
        None
    }

    fn task_text(&self, item: &ItemDeliveryState) -> Option<TaskText> {
        item.task.as_ref().map(|d| TaskText::Task { task_id: d.id.clone() })
    }

    fn runs(&self, item: &ItemDeliveryState) -> Vec<ItemRun> {
        item.run.iter().map(|r| ItemRun { run_id: r.run_id.clone(), state: r.state }).collect()
    }

    fn merge_commit(&self, _item_id: &str) -> Option<String> {
        None
    }

    fn recorded_hash(&self, _item_id: &str, _part: &str) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_analysis;
#[cfg(test)]
mod tests_convert;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_parse;
