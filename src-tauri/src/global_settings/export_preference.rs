//! The export preference of the per-project slot (GSS-FR-ERBX).
//!
//! One part of `global_settings.rs`. `DXP-document-export.md` DXP-FR-YDKJ owns
//! the meaning of the record; this module stores it as given.

use serde::{Deserialize, Serialize};

use super::GlobalSettingsStore;

/// GSS-FR-ERBX: the format and the folder of the last export of a project.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ExportPreference {
    pub format: String,
    /// An absolute folder of this computer.
    pub folder: String,
}

impl GlobalSettingsStore {
    /// GSS-FR-ERBX: the export preference of the project, or `None` before its
    /// first export.
    pub fn load_export_preference(&self, key: &str) -> Result<Option<ExportPreference>, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).export_preference)
    }

    /// GSS-FR-ERBX: replace the export preference of the project. After a write
    /// that fails, the earlier preference stays (DXP-FR-HMSM).
    pub fn save_export_preference(
        &self,
        key: &str,
        preference: ExportPreference,
    ) -> Result<(), String> {
        let earlier = self.load_export_preference(key)?;
        let saved = self.update_slot(key, |slot| slot.export_preference = Some(preference));
        if saved.is_err() {
            if let Some(slot) = self.lock()?.projects.get_mut(key) {
                slot.export_preference = earlier;
            }
        }
        saved
    }
}
