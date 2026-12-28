//! The run lists that the application reads: the project's run order, and what
//! the Tasks panel is told about the run of a task.

use serde::{Deserialize, Serialize};

use super::{GraduationRun, GraduationRunState};

/// GRD-FR-LGDV / GRD-FR-VLFO: the project's whole run order.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraduationQueue {
    pub project_key: String,
    /// Every run the project has made, in the project's run order.
    pub runs: Vec<GraduationRun>,
}

/// DRS-FR-VHMB: the change a task's propose run writes, and its stream.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOpenSpecChange {
    pub name: String,
    pub stream_id: String,
}

/// What the Tasks panel is told about a task's run (`DRS-FR-18`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskGraduation {
    pub run_id: String,
    pub state: GraduationRunState,
    /// DRS-FR-19: a non-terminal run holds the task.
    pub locked: bool,
    /// DRS-FR-KQTW: a run of this task has committed its work onto a stream
    /// and is not discarded.
    pub graduated: bool,
    /// DRS-FR-VHMB: present where that run is a propose run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openspec_change: Option<TaskOpenSpecChange>,
}
