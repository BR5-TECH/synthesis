//! The ticket search switch of a project (GSS-FR-TXWX).
//!
//! One part of `global_settings.rs`. `TIX-ticket-index.md` reads and writes it;
//! this module persists it and does not interpret it.

use super::GlobalSettingsStore;

impl GlobalSettingsStore {
    /// GSS-FR-TXWX: off when the author never turned it on.
    pub fn load_ticket_search(&self, key: &str) -> Result<bool, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).ticket_search.unwrap_or(false))
    }

    /// GSS-FR-TXWX: persist the switch in the slot of the project, keyed by
    /// project (GSS-FR-18), so every worktree of the repository reads it.
    pub fn save_ticket_search(&self, key: &str, enabled: bool) -> Result<(), String> {
        self.update_slot(key, |slot| slot.ticket_search = enabled.then_some(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GSS-FR-TXWX, TIX-FR-XPPW: off when unset, kept per project across a
    // reload, and a project move does not carry it to this computer.
    #[test]
    fn the_switch_is_off_by_default_and_a_move_does_not_carry_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        assert!(!store.load_ticket_search("/repo").unwrap());
        store.save_ticket_search("/repo", true).unwrap();

        let reloaded = GlobalSettingsStore::with_path(path);
        assert!(reloaded.load_ticket_search("/repo").unwrap());
        assert!(!reloaded.load_ticket_search("/other").unwrap());

        let moved = reloaded.project_slot("/repo").unwrap();
        reloaded.take_project_slot("/moved", moved).unwrap();
        assert!(!reloaded.load_ticket_search("/moved").unwrap());

        reloaded.save_ticket_search("/repo", false).unwrap();
        assert!(!reloaded.load_ticket_search("/repo").unwrap());
    }
}
