//! The graduation stage overrides of the user-global store (GSS-FR-XJYW).
//!
//! One part of `global_settings.rs`. `crate::agentic` checks and resolves
//! them (AIC-FR-STRK, AIC-FR-TYCZ); this module stores them as given.

use std::collections::BTreeMap;

use super::GlobalSettingsStore;

impl GlobalSettingsStore {
    /// GSS-FR-XJYW: the project's stage overrides, stage to vendor. Empty when
    /// nothing was chosen, also for a slot written before the field existed.
    pub fn load_agentic_stage_overrides(
        &self,
        key: &str,
    ) -> Result<BTreeMap<String, String>, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).agentic_stage_vendors)
    }

    /// GSS-FR-XJYW: record the vendor of one stage, or clear it with `None`.
    /// Keyed by project (GSS-FR-18). The other stage and the project override
    /// stay as they are.
    pub fn save_agentic_stage_override(
        &self,
        key: &str,
        stage: &str,
        vendor: Option<&str>,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| match vendor {
            Some(vendor) => {
                slot.agentic_stage_vendors.insert(stage.to_string(), vendor.to_string());
            }
            None => {
                slot.agentic_stage_vendors.remove(stage);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GSS-FR-XJYW: both stages persist across a reload, keyed by project, and a
    // clear of one stage keeps the other and the project override.
    #[test]
    fn stage_overrides_persist_per_project_and_clear_one_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        assert!(store.load_agentic_stage_overrides("/repo").unwrap().is_empty());
        store.save_agentic_override("/repo", "claude_code").unwrap();
        store.save_agentic_stage_override("/repo", "work", Some("codex")).unwrap();
        store.save_agentic_stage_override("/repo", "review", Some("claude_code")).unwrap();

        let reloaded = GlobalSettingsStore::with_path(path.clone());
        let stages = reloaded.load_agentic_stage_overrides("/repo").unwrap();
        assert_eq!(stages.get("work").map(String::as_str), Some("codex"));
        assert_eq!(stages.get("review").map(String::as_str), Some("claude_code"));
        assert!(reloaded.load_agentic_stage_overrides("/other").unwrap().is_empty());

        reloaded.save_agentic_stage_override("/repo", "work", None).unwrap();
        let stages = reloaded.load_agentic_stage_overrides("/repo").unwrap();
        assert_eq!(stages.get("work"), None);
        assert_eq!(stages.get("review").map(String::as_str), Some("claude_code"));
        assert_eq!(
            reloaded.load_agentic_override("/repo").unwrap().as_deref(),
            Some("claude_code")
        );
    }

    // GSS-FR-XJYW: a store written before the field existed reads both stages
    // as unset and keeps its other slot facts.
    #[test]
    fn a_slot_without_stage_overrides_reads_as_unset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        store.save_agentic_override("/repo", "codex").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("agenticStageVendors"));

        let reloaded = GlobalSettingsStore::with_path(path);
        assert!(reloaded.load_agentic_stage_overrides("/repo").unwrap().is_empty());
        assert_eq!(reloaded.load_agentic_override("/repo").unwrap().as_deref(), Some("codex"));
    }
}
