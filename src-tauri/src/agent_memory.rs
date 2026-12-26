//! `MEM-agent-memory.md`: the memory of the default agent.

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
