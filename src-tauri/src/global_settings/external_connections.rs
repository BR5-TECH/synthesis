//! The external connections and the saved port of the MCP server
//! (`GSS-global-settings-storage.md` GSS-FR-KIXN).

use std::sync::{Arc, RwLock};

use super::GlobalSettingsStore;
use crate::external_agents::connections::SavedConnections;

/// The connections as they were stored last, beside the store.
pub(super) type Index = RwLock<Option<Arc<SavedConnections>>>;

impl GlobalSettingsStore {
    /// The connections. A write of the store that is in progress does not delay
    /// the answer, except for the first one.
    pub fn load_external_connections(&self) -> Result<Arc<SavedConnections>, String> {
        if let Some(index) = self.external_index.read().unwrap_or_else(|e| e.into_inner()).as_ref()
        {
            return Ok(Arc::clone(index));
        }
        let state = self.lock()?;
        Ok(self.keep_external(state.external_connections.clone()))
    }

    /// Called under the lock of the store, so the index follows the last write.
    fn keep_external(&self, saved: SavedConnections) -> Arc<SavedConnections> {
        let saved = Arc::new(saved);
        *self.external_index.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&saved));
        saved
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
        let before = std::mem::replace(&mut state.external_connections, next.clone());
        self.persist(&state).inspect_err(|_| state.external_connections = before)?;
        self.keep_external(next);
        Ok(Ok(()))
    }
}
