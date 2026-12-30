//! The delegation of parts of a task to sub-agents (`DLG-agent-delegation.md`):
//! the A2A shapes, the stored record that the delegation card shows, the live
//! state of a delegation that runs, and the time limit setting. The turns of the
//! sub-agents belong to `crate::agent_conversations`.

pub mod a2a;
pub mod commands;
mod host;
pub mod record;
pub mod remote;
mod run;
pub mod settings;

pub use host::{Delegations, SlotGuard, MAX_SUB_AGENTS};
pub use run::DelegationRun;
