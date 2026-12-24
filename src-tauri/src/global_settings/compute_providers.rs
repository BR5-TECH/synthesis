//! The compute provider registry (`GSS-global-settings-storage.md`
//! GSS-FR-CPRV).

use super::GlobalSettingsStore;
use crate::compute::registry::ProviderRecord;

impl GlobalSettingsStore {
    /// The provider records of `crate::compute`.
    pub fn load_compute_providers(&self) -> Result<Vec<ProviderRecord>, String> {
        Ok(self.lock()?.compute_providers.iter().cloned().map(ProviderRecord::settled).collect())
    }

    /// Replace the provider records and persist.
    pub fn save_compute_providers(&self, records: Vec<ProviderRecord>) -> Result<(), String> {
        let mut state = self.lock()?;
        let before = std::mem::replace(&mut state.compute_providers, records);
        self.persist(&state).inspect_err(|_| state.compute_providers = before)
    }
}
