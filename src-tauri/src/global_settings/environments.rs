//! The remote environments of the author (`GSS-global-settings-storage.md`
//! GSS-FR-ENVR).

use super::GlobalSettingsStore;
use crate::environment::laptop::record::EnvironmentRecord;

impl GlobalSettingsStore {
    pub fn load_environments(&self) -> Result<Vec<EnvironmentRecord>, String> {
        Ok(self.lock()?.environments.clone())
    }

    /// Change the records and store them. A failed write changes nothing.
    pub fn change_environments<T>(
        &self,
        change: impl FnOnce(&mut Vec<EnvironmentRecord>) -> T,
    ) -> Result<T, String> {
        let mut state = self.lock()?;
        let before = state.environments.clone();
        let answer = change(&mut state.environments);
        if state.environments != before {
            self.persist(&state).inspect_err(|_| state.environments = before)?;
        }
        Ok(answer)
    }

    /// RNC-FR-REOP.
    pub fn load_environment_windows(&self) -> Result<Vec<String>, String> {
        Ok(self.lock()?.environment_windows.clone())
    }

    pub fn save_environment_windows(&self, addresses: Vec<String>) -> Result<(), String> {
        let mut state = self.lock()?;
        if state.environment_windows == addresses {
            return Ok(());
        }
        let before = std::mem::replace(&mut state.environment_windows, addresses);
        self.persist(&state).inspect_err(|_| state.environment_windows = before)
    }

    /// The recent projects of an environment leave with its record.
    pub fn forget_environment_projects(&self, environment: &str) -> Result<(), String> {
        let mut state = self.lock()?;
        state.recent_projects.retain(|recent| {
            crate::environment::address::parse(&recent.path)
                .is_none_or(|(known, _)| known != environment)
        });
        self.persist(&state)
    }
}
