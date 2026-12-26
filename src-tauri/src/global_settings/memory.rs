//! The settings of the agent memory (GSS-FR-ISEW, MEM-FR-HXJH).

use serde::{Deserialize, Serialize};

use super::GlobalSettingsStore;

/// Each switch is on where the store does not hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemorySettings {
    pub enabled: bool,
    pub review: bool,
}

impl Default for MemorySettings {
    fn default() -> Self {
        MemorySettings { enabled: true, review: true }
    }
}

impl GlobalSettingsStore {
    pub fn load_memory_settings(&self) -> Result<MemorySettings, String> {
        Ok(self.lock()?.memory)
    }

    pub fn save_memory_settings(&self, settings: MemorySettings) -> Result<(), String> {
        let mut state = self.lock()?;
        state.memory = settings;
        self.persist(&state)
    }
}
