//! The agent group settings of the user-global store (GSS-FR-ARIP).
//!
//! One part of `global_settings.rs`. `PSS-project-settings-storage.md` reads and
//! writes these; this module persists them and interprets neither.

use super::GlobalSettingsStore;
use crate::agent_groups::AgentGroupSettings;
use crate::delegation::settings::DelegationSettings;

impl GlobalSettingsStore {
    /// GSS-FR-ARIP: the project's agent group settings, on and 60 seconds
    /// where nothing was written.
    pub fn load_agent_group_settings(&self, key: &str) -> Result<AgentGroupSettings, String> {
        let state = self.lock()?;
        let slot = Self::slot(&state, key);
        let defaults = AgentGroupSettings::default();
        Ok(AgentGroupSettings {
            enabled: slot.agent_group_enabled.unwrap_or(defaults.enabled),
            join_timeout_secs: slot
                .agent_group_join_timeout_secs
                .unwrap_or(defaults.join_timeout_secs),
        })
    }

    /// GSS-FR-ARIP: persist the project's agent group settings in its slot,
    /// keyed by project (GSS-FR-18). The values are stored as given; the range of
    /// the timeout is checked by the caller (PSS-FR-CQML).
    pub fn save_agent_group_settings(
        &self,
        key: &str,
        settings: &AgentGroupSettings,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| {
            slot.agent_group_enabled = Some(settings.enabled);
            slot.agent_group_join_timeout_secs = Some(settings.join_timeout_secs);
        })
    }
}

impl GlobalSettingsStore {
    /// PSS-FR-RBDQ: the project's delegation settings, 300 seconds where
    /// nothing was written.
    pub fn load_delegation_settings(&self, key: &str) -> Result<DelegationSettings, String> {
        let state = self.lock()?;
        let slot = Self::slot(&state, key);
        Ok(DelegationSettings {
            time_limit_secs: slot
                .delegation_time_limit_secs
                .unwrap_or(DelegationSettings::default().time_limit_secs),
        })
    }

    /// PSS-FR-RBDQ: persist the value in the project's slot. The range is
    /// checked by the caller.
    pub fn save_delegation_settings(
        &self,
        key: &str,
        settings: &DelegationSettings,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| {
            slot.delegation_time_limit_secs = Some(settings.time_limit_secs);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GSS-FR-ARIP, PSS-FR-PARJ: the defaults, and both values survive a reload of
    // `synthesis.toml`, keyed by project. Nothing is written to a file of the project.
    #[test]
    fn agent_group_settings_default_persist_and_are_keyed_by_project() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        assert_eq!(
            store.load_agent_group_settings("/repo").unwrap(),
            AgentGroupSettings { enabled: true, join_timeout_secs: 60 }
        );
        store
            .save_agent_group_settings(
                "/repo",
                &AgentGroupSettings { enabled: true, join_timeout_secs: 90 },
            )
            .unwrap();
        let reloaded = GlobalSettingsStore::with_path(path);
        assert_eq!(
            reloaded.load_agent_group_settings("/repo").unwrap(),
            AgentGroupSettings { enabled: true, join_timeout_secs: 90 }
        );
        assert_eq!(
            reloaded.load_agent_group_settings("/other").unwrap(),
            AgentGroupSettings::default()
        );
    }

    // PSS-FR-RBDQ, PSS-FR-PARJ: the delegation time limit is 300 by default,
    // survives a reload, and is keyed by project.
    #[test]
    fn the_delegation_time_limit_persists_per_project() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        assert_eq!(store.load_delegation_settings("/repo").unwrap().time_limit_secs, 300);
        store
            .save_delegation_settings("/repo", &DelegationSettings { time_limit_secs: 45 })
            .unwrap();
        let reloaded = GlobalSettingsStore::with_path(path);
        assert_eq!(reloaded.load_delegation_settings("/repo").unwrap().time_limit_secs, 45);
        assert_eq!(reloaded.load_delegation_settings("/other").unwrap().time_limit_secs, 300);
    }

    // GSS-FR-ARIP, PSS-FR-CQML: a switch that was saved off stays off after a
    // reload. Only an unset switch reads as on.
    #[test]
    fn a_switch_saved_off_stays_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        store
            .save_agent_group_settings(
                "/repo",
                &AgentGroupSettings { enabled: false, join_timeout_secs: 60 },
            )
            .unwrap();
        let reloaded = GlobalSettingsStore::with_path(path);
        assert!(!reloaded.load_agent_group_settings("/repo").unwrap().enabled);
        assert!(reloaded.load_agent_group_settings("/other").unwrap().enabled);
    }

    // GSS-FR-ARIP: a slot that a hand edit or an older build wrote reads each
    // field alone. A stored timeout with no switch reads as on, and a stored
    // `false` reads as off.
    #[test]
    fn each_field_of_a_written_slot_falls_back_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        std::fs::write(
            &path,
            "[projects.\"/timeout-only\"]\nagentGroupJoinTimeoutSecs = 90\n\n\
             [projects.\"/saved-off\"]\nagentGroupEnabled = false\n",
        )
        .unwrap();
        let store = GlobalSettingsStore::with_path(path);
        assert_eq!(
            store.load_agent_group_settings("/timeout-only").unwrap(),
            AgentGroupSettings { enabled: true, join_timeout_secs: 90 }
        );
        assert_eq!(
            store.load_agent_group_settings("/saved-off").unwrap(),
            AgentGroupSettings { enabled: false, join_timeout_secs: 60 }
        );
    }
}
