//! `FOR-factory-orchestrator.md`: the deterministic code that decides when
//! approved work may start. It keeps the Factory state, computes the status
//! of each item with a pure function, and gives the eligible tasks
//! to the run queue of `GRD-graduation.md`. It is not an AI agent, and it
//! never runs an agent itself.

pub mod effects;
pub mod events;
pub mod facts;
pub mod fingerprint;
pub mod go;
pub mod model;
pub mod oplog;
pub mod ops_adhoc;
pub mod ops_control;
pub mod ops_create_tasks;
pub mod ops_go_tasks;
pub mod ops_holds;
pub mod ops_items;
pub mod ops_publish;
pub mod ops_shelf;
pub mod outside;
pub mod plan;
pub mod queue_change;
pub mod ready;
pub mod recompute;
pub mod roles;
pub mod run_profiles;
pub mod snapshot;
pub mod start;
pub mod status;
pub mod store;
pub mod task_branches;
pub mod waits;

#[cfg(test)]
mod tests_adhoc;
#[cfg(test)]
mod tests_create_tasks;
#[cfg(test)]
pub(crate) mod tests_fake;
#[cfg(test)]
mod tests_fingerprint_ops;
#[cfg(test)]
mod tests_github;
#[cfg(test)]
mod tests_holds;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_ready;
#[cfg(test)]
mod tests_slots;
#[cfg(test)]
mod tests_start;
#[cfg(test)]
pub(crate) mod tests_start_due;
#[cfg(test)]
mod tests_status;
