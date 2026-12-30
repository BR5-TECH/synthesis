//! The graduation loop (`../ai/GRL-graduation-loop.md`).
//!
//! Two phases and no more. A **work** turn drives an execution agent against the
//! run's work stream until the agent reports the task finished, and a **review**
//! turn judges what it wrote. A review that answers `ready` ends the run; one
//! that asks for revision starts one further pass, and a second review that
//! still asks for revision stops the run for the author.
//!
//! The loop enforces no shape on the work. It tells the agent what was asked for
//! and where to find the project's own instructions; what a change must contain
//! is the project's rule rather than this module's (GRL-FR-DAIB).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::implementation_agents::protocol::{
    AgentTaskRequest, Cancellation, ExecutionControls, ResultContract, SessionRef, PROTOCOL_VERSION,
};
use crate::implementation_agents::{
    AgentTurn, AuthorChannel, CancellationToken, ExchangeScope, FailureCause, ProcessOutcome,
    TurnFailure, TurnObservers, TurnReport, TurnWorkspace,
};
use crate::log_fields;
use crate::logging::{self, Domain};

use super::{
    observability, transitions, GraduationDecision, GraduationEscalationAnswer,
    GraduationEscalationOrigin, GraduationEscalationQuestion, GraduationInterruptionReason,
    GraduationQueue, GraduationResumeRef, GraduationRun, GraduationRunState, GraduationState,
    ReviewHistoryEntry, ReviewOutcome, ReviewSeverity, ReviewVerdict,
};

pub mod change_review;
pub mod check_gate;
pub mod check_tree;
pub mod checks_folder;
mod claim;
#[cfg(test)]
pub(crate) use claim::release_claim;
pub(crate) use moved_on::AGENT_CONTAINER_RUNNING;
pub mod corrections;
mod dispatch;
pub mod drift_checkout;
mod drift_drive;
mod drift_turn;
pub mod drive;
pub mod image_probe;
mod kept_answer;
pub mod merge_drive;
pub(crate) mod merge_restart;
pub mod merge_specs_review;
pub mod merge_workspace;
mod moved_on;
pub mod openspec_block;
pub mod openspec_review;
pub mod phases;
mod plan_record;
mod plan_turns;
pub mod pr_summary_checkout;
mod pr_summary_drive;
pub mod prompts;
pub mod proof_input;
pub(crate) mod proof_step;
pub mod review_checkout;
mod revise;
mod rework_finish;
pub mod rework_workspace;
#[cfg(test)]
pub mod scripted;
pub mod seams;
pub mod settings;
pub mod stops;
pub mod task_input;
mod throwaway_checkout;
pub mod time_budget;
mod tool_escalation;
pub mod turns;
pub(crate) mod verdicts;
mod work_turn;

#[cfg(test)]
pub(crate) use drive::drive_for_test;
pub use drive::{spawn, spawn_with};
pub use openspec_block::{clear_failed_check_for, is_openspec_blocker};
pub use phases::*;
pub use prompts::*;
pub(crate) use rework_finish::hunks_of;
pub use seams::{GraduationDispatch, ProjectAgents};
pub use settings::LoopSettings;
pub(in crate::graduation) use stops::detail_of;
pub use task_input::*;
