//! The workspace state of the per-project slot (GSS-FR-WKST).
//!
//! One part of `global_settings.rs`. The tab strip saves its tabs here
//! (`../ui/TAB-tabs.md` TAB-FR-WQPN) through `PSS-project-settings-storage.md`
//! PSS-FR-HQZO. This module stores the record as given and validates no tab:
//! the shell owns the meaning of each tab and checks it on restore.

use serde::{Deserialize, Serialize};

use super::GlobalSettingsStore;

/// GSS-FR-WKST: the saved tab strip of a project.
///
/// Scalars come before `tabs`, because TOML emits a table's scalar values
/// before its arrays of tables and serde writes fields in declaration order.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkspaceState {
    /// The shape of the record the shell wrote.
    pub version: u32,
    /// The id of the active tab.
    pub active_tab: String,
    /// The tabs in strip order.
    pub tabs: Vec<PersistedTab>,
}

/// GSS-FR-WKST: one saved tab.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct PersistedTab {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub pinned: bool,
    /// JSON the shell owns and validates. A string, so the union-typed fields
    /// of a tab never meet TOML, which has no null.
    pub data: String,
    /// The scroll offsets of the tab, keyed by surface. A table, so it comes
    /// after the scalars of the tab.
    pub scroll: std::collections::BTreeMap<String, f64>,
}

impl GlobalSettingsStore {
    /// GSS-FR-WKST: the project's saved tab strip, or `None` when the strip
    /// was never saved.
    pub fn load_project_workspace(&self, key: &str) -> Result<Option<WorkspaceState>, String> {
        let state = self.lock()?;
        Ok(Self::slot(&state, key).workspace)
    }

    /// GSS-FR-WKST: replace the project's saved tab strip. Keyed by project
    /// (GSS-FR-18), so every worktree of a repository reads the same record.
    pub fn save_project_workspace(
        &self,
        key: &str,
        workspace: WorkspaceState,
    ) -> Result<(), String> {
        self.update_slot(key, |slot| slot.workspace = Some(workspace))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WorkspaceState {
        WorkspaceState {
            version: 1,
            active_tab: "art:docs/a.md".into(),
            tabs: vec![
                PersistedTab {
                    id: "dashboard".into(),
                    kind: "dashboard".into(),
                    label: "Dashboard".into(),
                    pinned: true,
                    data: "{}".into(),
                    scroll: Default::default(),
                },
                PersistedTab {
                    id: "art:docs/a.md".into(),
                    kind: "editor".into(),
                    label: "a.md".into(),
                    pinned: false,
                    data: r#"{"artifactId":"docs/a.md","type":null}"#.into(),
                    scroll: std::collections::BTreeMap::from([("editor".to_string(), 412.5)]),
                },
            ],
        }
    }

    // GSS-FR-WKST, PSS-FR-HQZO: the strip survives a write of `synthesis.toml`
    // and a fresh read, in order and with its scroll offsets, and the JSON of a
    // tab comes back byte for byte (a `null` inside it included).
    #[test]
    fn workspace_state_round_trips_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        assert_eq!(store.load_project_workspace("/dev/acme").unwrap(), None);
        store.save_project_workspace("/dev/acme", sample()).unwrap();
        let reloaded = GlobalSettingsStore::with_path(path);
        assert_eq!(reloaded.load_project_workspace("/dev/acme").unwrap(), Some(sample()));
    }

    // GSS-FR-WKST, GSS-FR-18: two projects keep two strips, and the layout of
    // the same slot is not touched by a save of the strip.
    #[test]
    fn workspace_state_is_keyed_by_project_and_leaves_the_layout_alone() {
        let store = GlobalSettingsStore::in_memory();
        let layout =
            crate::layout::LayoutPreferences { vertical_panel_fraction: 0.3, ..Default::default() };
        store.save_project_layout("/dev/acme", layout.clone()).unwrap();
        store.save_project_workspace("/dev/acme", sample()).unwrap();
        assert_eq!(store.load_project_workspace("/dev/other").unwrap(), None);
        assert_eq!(store.load_project_layout("/dev/acme").unwrap(), Some(layout));
    }

    // GSS-FR-WKST: a later save replaces the strip whole.
    #[test]
    fn a_later_save_replaces_the_strip() {
        let store = GlobalSettingsStore::in_memory();
        store.save_project_workspace("/p", sample()).unwrap();
        let empty = WorkspaceState { version: 1, active_tab: "dashboard".into(), tabs: vec![] };
        store.save_project_workspace("/p", empty.clone()).unwrap();
        assert_eq!(store.load_project_workspace("/p").unwrap(), Some(empty));
    }

    // GSS-FR-WKST: a record with fields this build does not know, or without
    // fields it expects, still loads.
    #[test]
    fn a_partial_record_reads_with_defaults() {
        let parsed: WorkspaceState =
            serde_json::from_str(r#"{ "activeTab": "x", "extra": 1, "tabs": [{ "id": "x" }] }"#)
                .unwrap();
        assert_eq!(parsed.version, 0);
        assert_eq!(parsed.tabs[0].kind, "");
        assert!(parsed.tabs[0].scroll.is_empty());
    }
}
