//! The Factory: the deterministic core that decides when approved work may
//! start (`FOR-factory-orchestrator.md`), and the HLD index that links the
//! HLD to the delivered work (`HLI-hld-index.md`).
//!
//! The Factory settings (FOR-FR-KQRA) are in [`settings`], the orchestrator
//! in [`orchestrator`], the decision inbox (`DIB-decision-inbox.md`) in
//! [`inbox`], and spend and limits (`SPL-spend-and-limits.md`) in [`spend`].
//! The orchestrator gives the HLD index its facts through
//! [`hld::FactoryFacts`].

pub mod commands;
pub mod commands_orchestrator;
pub mod error;
pub mod hld;
pub mod inbox;
pub mod orchestrator;
pub mod settings;
pub mod spend;

pub use error::FactoryError;

#[cfg(test)]
mod tests_settings;
