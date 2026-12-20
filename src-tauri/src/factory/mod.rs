//! The Factory: the deterministic core that decides when approved work may
//! start (`FOR-factory-orchestrator.md`), and the HLD index that links the
//! HLD to the delivered work (`HLI-hld-index.md`).
//!
//! This build holds the Factory settings (FOR-FR-KQRA) and the HLD index. The
//! orchestrator state, the statuses, and the run starts come in the modules
//! that follow; they read the settings through [`settings`] and give the HLD
//! index the recorded hashes through [`hld::FactoryFacts`].

pub mod commands;
pub mod error;
pub mod hld;
pub mod settings;

pub use error::FactoryError;

#[cfg(test)]
mod tests_settings;
