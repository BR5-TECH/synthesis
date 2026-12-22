//! The GitHub App registry (`GSS-global-settings-storage.md` GSS-FR-DBCD).

use super::GlobalSettingsStore;

impl GlobalSettingsStore {
    /// The App records of `crate::github_apps`.
    pub fn load_github_app_registry(
        &self,
    ) -> Result<Vec<crate::github_apps::GithubAppRecord>, String> {
        Ok(self.lock()?.github_apps.clone())
    }

    /// Replace the App records and persist.
    pub fn save_github_app_registry(
        &self,
        records: Vec<crate::github_apps::GithubAppRecord>,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        let before = std::mem::replace(&mut state.github_apps, records);
        // A record that is not on the disk must not appear with a later save:
        // its key is removed again (GAC-FR-IDRH).
        self.persist(&state).inspect_err(|_| state.github_apps = before)
    }
}
