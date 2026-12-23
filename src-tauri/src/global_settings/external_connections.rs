//! The external connections and the saved port of the MCP server
//! (`GSS-global-settings-storage.md` GSS-FR-KIXN).

use super::GlobalSettingsStore;
use crate::external_agents::connections::SavedConnections;

impl GlobalSettingsStore {
    pub fn load_external_connections(&self) -> Result<SavedConnections, String> {
        Ok(self.lock()?.external_connections.clone())
    }

    /// Change the connections under one lock. A refusal of `apply`, and a write
    /// that fails, change nothing.
    pub fn update_external_connections<E>(
        &self,
        apply: impl FnOnce(&mut SavedConnections) -> Result<(), E>,
    ) -> Result<Result<(), E>, String> {
        let mut state = self.lock()?;
        let mut next = state.external_connections.clone();
        if let Err(refusal) = apply(&mut next) {
            return Ok(Err(refusal));
        }
        let before = std::mem::replace(&mut state.external_connections, next);
        self.persist(&state).inspect_err(|_| state.external_connections = before)?;
        Ok(Ok(()))
    }
}
