//! The shapes of a Go (`FOR-factory-orchestrator.md` "Contract surface").

use serde::{Deserialize, Serialize};

use crate::flow_overlap::Overlap;
use crate::map_plan::RowEdits;
use crate::project_settings::factory_settings::{AutonomyLevel, MergeRule};

use super::super::model::{FactoryState, Hold, TaskOrder};

/// The edits of the author over one row of a package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageEdits {
    pub row_key: String,
    pub edits: RowEdits,
}

/// MPR-FR-SDHR: what a package makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageKind {
    Feature,
    /// A defect with its one task.
    Defect,
    /// FOR-FR-GNRE: a ticket of the kind task with its one task.
    Task,
}

impl PackageKind {
    /// FOR-FR-DITV, FOR-FR-GNRE: the package is one plan item with one task as its
    /// text, and the task has no line of its own.
    pub fn is_single(self) -> bool {
        self != Self::Feature
    }
}

/// FOR-FR-UBZD: what a Go covers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum GoScope {
    Package {
        discussion_id: String,
        proposal_id: String,
        /// The row of the feature, or of the defect.
        row_key: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        edits: Vec<PackageEdits>,
    },
    Feature {
        item_id: String,
    },
    Milestone {
        item_id: String,
    },
    Release {
        name: String,
    },
    Items {
        item_ids: Vec<String>,
    },
}

impl GoScope {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Package { .. } => "package",
            Self::Feature { .. } => "feature",
            Self::Milestone { .. } => "milestone",
            Self::Release { .. } => "release",
            Self::Items { .. } => "items",
        }
    }

    /// FOR-FR-KXZU: the scope as the Factory state keeps it. It holds no text,
    /// so the edits of the author are left out.
    pub fn stored(&self) -> GoScope {
        let mut scope = self.clone();
        if let Self::Package { edits, .. } = &mut scope {
            edits.clear();
        }
        scope
    }
}

/// FOR-FR-LPUN: one thing that the author saw: a plan item, an unpublished
/// task by its task id, or a row of a package by its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    pub id: String,
    pub fingerprint: String,
}

/// FOR-FR-URID: a task that the Go creates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Creates {
    pub id: String,
    /// The id of the task. `None` for a row of a package that is
    /// not accepted yet.
    pub task_id: Option<String>,
    pub name: String,
    pub feature_id: String,
    pub after: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitKind {
    Item,
    External,
    /// The item has a level of its own, so the author starts it.
    Author,
}

/// FOR-FR-URID: one thing that work waits on. `id` is `None` outside the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WaitOn {
    pub kind: WaitKind,
    pub id: Option<String>,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Waits {
    pub id: String,
    pub on: Vec<WaitOn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOutReason {
    Shelved,
    #[serde(rename = "no_text")]
    NoTaskText,
    DeliveredOutside,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub id: String,
    pub reason: LeftOutReason,
}

/// FOR contract surface `GoPreview`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoPreview {
    pub scope: GoScope,
    pub plan_revision: String,
    /// What a package makes. `None` for another scope.
    pub makes: Option<PackageKind>,
    /// BTD-FR-UKLN: the number of the ticket that the package takes into the plan.
    pub ticket: Option<u64>,
    pub seen: Vec<Seen>,
    pub approves: Vec<String>,
    pub creates: Vec<Creates>,
    pub starts_now: Vec<String>,
    pub waits: Vec<Waits>,
    pub left_out: Vec<LeftOut>,
    pub overlaps: Vec<Overlap>,
    pub merge_rule: MergeRule,
    pub level_before: AutonomyLevel,
}

/// The arguments of `go_factory`.
#[derive(Clone, Debug)]
pub struct Go {
    pub scope: GoScope,
    pub plan_revision: String,
    pub seen: Vec<Seen>,
    pub order: Vec<TaskOrder>,
    pub hold: Vec<Hold>,
    pub merge_rule: Option<MergeRule>,
}

/// FOR-FR-TNRU: the step where a Go is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoStep {
    #[default]
    Package,
    Tasks,
    Holds,
    MergeRule,
    Approvals,
    Level,
}

impl GoStep {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::Tasks => "tasks",
            Self::Holds => "holds",
            Self::MergeRule => "merge_rule",
            Self::Approvals => "approvals",
            Self::Level => "level",
        }
    }
}

/// The failure that stopped a Go. `id` names what it is about, where it is
/// about one thing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GoError {
    pub code: String,
    pub message: String,
    pub id: Option<String>,
}

/// FOR-FR-TNRU: what an accepted row of a package made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub row_key: String,
    /// The plan item, or the task.
    pub id: String,
    pub fingerprint: String,
}

/// FOR-FR-TNRU: a Go that is not complete, as the Factory state keeps it. It
/// holds no text: the error is its code alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoRecord {
    pub scope: GoScope,
    pub seen: Vec<Seen>,
    #[serde(default)]
    pub made: Vec<Made>,
    pub step: GoStep,
    #[serde(default)]
    pub error: Option<String>,
}

/// FOR contract surface: an entry of `gos` of `FactoryState`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GoView {
    pub scope: GoScope,
    pub step: GoStep,
    pub error: Option<String>,
}

impl GoView {
    pub fn of(record: &GoRecord) -> Self {
        GoView { scope: record.scope.clone(), step: record.step, error: record.error.clone() }
    }
}

/// FOR contract surface `GoAnswer`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoAnswer {
    pub complete: bool,
    pub step: Option<GoStep>,
    pub error: Option<GoError>,
    /// FOR-FR-AXWL: the first status that GitHub did not take.
    pub status_error: Option<crate::factory::FactoryError>,
    pub state: FactoryState,
}
