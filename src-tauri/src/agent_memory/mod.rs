//! `MEM-agent-memory.md`: the memory of an agent. Each memory has one owner, the
//! identity of its agent (MEM-FR-OYKK).
//!
//! `core` holds the rules, and calls the ports of `ports` alone. The adapters
//! are `sqlite` and `in_memory` for the store, `sources` for the state of a
//! source, and the evidence of `crate::agent_conversations`. `assembly` selects
//! them.

pub mod assembly;
pub mod commands;
pub mod core;
mod episodes_of;
pub(crate) mod in_memory;
pub mod model;
pub mod okf;
pub mod ports;
pub mod provenance;
mod sources;
mod sqlite;
pub mod text;

#[cfg(test)]
mod store_contract_tests;
#[cfg(test)]
mod tests;

pub use assembly::{
    authors_memory, claim_moved, default_identity, dreams_are_on, is_on, memory_for_dream,
    memory_for_turn, memory_identity, memory_of, owners_in_project, MemoryHost,
};
pub use core::AgentMemory;
pub use episodes_of::EpisodesOf;

/// MEM-FR-BHBA, MEM-FR-YAMG: which store keeps the memory of this process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoreChoice {
    #[default]
    Sqlite,
    InMemory,
    Off,
}

static CHOICE: std::sync::OnceLock<StoreChoice> = std::sync::OnceLock::new();

/// Choose the store, before anything reads memory. A later call changes nothing.
pub fn choose_store(choice: StoreChoice) {
    let _ = CHOICE.set(choice);
}

pub fn chosen_store() -> StoreChoice {
    CHOICE.get().copied().unwrap_or_default()
}
