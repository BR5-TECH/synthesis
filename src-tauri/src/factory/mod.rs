//! The Factory: the deterministic core that decides when approved work may
//! start (`FOR-factory-orchestrator.md`), and the HLD index that links the
//! HLD to the delivered work (`HLI-hld-index.md`).
//!
//! The Factory settings (FOR-FR-KQRA) are in [`settings`], the orchestrator
//! in [`orchestrator`], the decision inbox (`DIB-decision-inbox.md`) in
//! [`inbox`], and spend and limits (`SPL-spend-and-limits.md`) in [`spend`].
//! The orchestrator gives the HLD index its facts through
//! [`hld::FactoryFacts`]. The Factory discussions (`FDS-factory-discussions.md`)
//! are in [`discussions`], Reconcile (`RCN-reconcile.md`) in [`reconcile`], and
//! the task coverage check (`TCV-task-coverage.md`) in [`coverage`]. The brief
//! (`FBR-factory-brief.md`) is in [`brief`], and the way in for work from
//! outside (`FIN-factory-intake.md`) in [`intake`]. The drift checks
//! (`DRF-drift-checks.md`) are in [`drift`].

pub mod brief;
pub mod commands;
pub mod commands_discussions;
pub mod commands_orchestrator;
pub mod coverage;
pub mod decided;
pub mod discussions;
pub mod drift;
pub mod error;
pub mod hld;
pub mod hld_text;
pub mod inbox;
pub mod intake;
pub mod maintainer;
pub mod merge_rule;
pub mod orchestrator;
pub mod reconcile;
pub mod run_change_facts;
pub mod run_facts;
pub mod settings;
pub mod spend;

pub use error::FactoryError;

#[cfg(test)]
mod tests_settings;
