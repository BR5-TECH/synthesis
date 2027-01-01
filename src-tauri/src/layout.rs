//! Layout preferences (SNV-shell-navigation.md SNV-FR-08/11/12/13).
//!
//! Panel sizing/side/collapse/hide state plus the main window's outer
//! dimensions and maximized state, persisted across sessions.
//!
//! They live in the **user-global per-project slot**
//! (`GSS-global-settings-storage.md` GSS-FR-17 /
//! `PSS-project-settings-storage.md` PSS-FR-06), not in either project store.
//! A project's `.synthesis/` is committed content, so a repository holds one
//! copy per worktree — persisting the layout there would reshuffle panel widths
//! and window geometry every time the active worktree changed. Holding it
//! against the project's identity anchor instead is what keeps the shell's
//! shape stable across a switch (SNV-FR-32). With no project open the pair
//! falls back to a global default slot, so the first project opened inherits a
//! sensible layout.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::global_settings::GlobalSettingsStore;
use crate::project::ProjectState;

/// Layout preferences persisted across sessions.
///
/// Per `specifications/ui/SNV-shell-navigation.md` (SNV-FR-08, SNV-FR-11, SNV-FR-12, SNV-FR-13)
/// the payload carries panel sizing, panel side, collapse/hide state, AND the
/// main window's outer dimensions and maximized state. Field names are
/// camelCase on the wire so the frontend can send them verbatim.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct LayoutPreferences {
    /// Width of the vertical panel as a **fraction of the shell's inner width**
    /// (the window's content width less the activity bar) — SNV-FR-34.
    ///
    /// A fraction rather than a pixel count so a project restored on a display
    /// of a different size keeps its proportions (SNV-FR-35). This module stores
    /// whatever value it is given; the clamping — a 180 px floor and a 50%
    /// ceiling, floor winning when the shell is too narrow for both — is owned
    /// by the shell (SNV-FR-34), because only it knows the live shell width.
    ///
    /// `0.0` (the default) means "never persisted", and the shell substitutes
    /// its own default fraction.
    pub vertical_panel_fraction: f64,
    /// Height of the bottom panel in CSS pixels.
    pub bottom_panel_height: f64,
    /// Which edge the vertical panel + activity bar live on.
    pub vertical_panel_side: VerticalPanelSide,
    /// Whether the vertical panel is collapsed to icon-only.
    pub vertical_panel_collapsed: bool,
    /// Whether the vertical panel is fully hidden.
    pub vertical_panel_hidden: bool,
    /// Whether the bottom panel is collapsed.
    pub bottom_panel_collapsed: bool,
    /// Whether the bottom panel is fully hidden.
    ///
    /// Optional because, unlike the vertical panel, the bottom panel's default
    /// is *closed*: a plain `bool` defaults to `false`, so a record written for
    /// some unrelated field (a splitter drag, a window resize) would read back
    /// as "explicitly shown" and open the panel uninvited on the next launch.
    /// `None` means the author has never decided, and the shell keeps it shut.
    pub bottom_panel_hidden: Option<bool>,
    /// Which surface the bottom panel renders — SNV-FR-08 / GSS-FR-17.
    ///
    /// The bottom panel shows exactly one of Runs / Git / History at a time,
    /// chosen from the activity bar's bottom-panel cluster (SNV-FR-44), and the
    /// choice is a property of the project rather than of the session: reopening
    /// a project returns the author to the surface they were last working in.
    /// Defaults to `Runs`, the surface a project with no persisted layout opens
    /// on (RUN-FR-01).
    pub bottom_panel_surface: BottomSurface,
    /// Persisted outer width of the main window in CSS pixels (SNV-FR-08/SNV-FR-12).
    pub main_window_outer_width: f64,
    /// Persisted outer height of the main window in CSS pixels (SNV-FR-08/SNV-FR-12).
    pub main_window_outer_height: f64,
    /// Persisted main-window maximized state (SNV-FR-08/SNV-FR-12).
    pub main_window_maximized: bool,
    /// SNV-FR-08: the split of each task's New Artifact tab between its
    /// document column and its discussion column
    /// (`DDS-task-discussion.md` DDS-FR-PNXR), keyed by task id.
    ///
    /// Here rather than on the task's own record because `draft.toml` is
    /// committed content that travels with the task, and how one author has
    /// arranged their columns is a view preference rather than part of what the
    /// task says. The value is a preset name or a fraction; this module stores
    /// whatever it is given and the shell decides what is valid.
    #[serde(rename = "draftDiscussionRatios")]
    pub task_discussion_ratios: std::collections::BTreeMap<String, String>,
    /// SNV-FR-08: whether each task's discussion column is hidden
    /// (`DDS-task-discussion.md` DDS-FR-XQMF), keyed by task id.
    ///
    /// Beside the ratio rather than inside it, because hiding a column is not
    /// narrowing it: the narrowest either column is dragged to is one that can
    /// still be read, and a task that is read rather than discussed takes the
    /// whole tab. A task with no entry has never been hidden.
    #[serde(rename = "draftDiscussionHidden")]
    pub task_discussion_hidden: std::collections::BTreeMap<String, bool>,
    /// SNV-FR-08: the split of each file's Editor tab between its document
    /// column and its discussion column (`DDS-task-discussion.md`
    /// DDS-FR-PNXR, `CMT-comments.md` CMT-FR-30), keyed by the file's
    /// project-relative path.
    ///
    /// Separate from the task map because a task id and a path are two kinds
    /// of key. A value is stored as it is given, as for a task.
    pub file_discussion_ratios: std::collections::BTreeMap<String, String>,
    /// SNV-FR-08: whether each file's discussion column is hidden
    /// (`DDS-task-discussion.md` DDS-FR-XQMF, `CMT-comments.md` CMT-FR-30),
    /// keyed by the file's project-relative path. A file with no entry shows
    /// its column.
    pub file_discussion_hidden: std::collections::BTreeMap<String, bool>,
    /// SNV-FR-08 / PGV-FR-WQTB: whether each file shows in the page view of
    /// its Editor tab, keyed by the file's project-relative path. A file with
    /// no entry shows as one continuous sheet.
    pub file_page_view: std::collections::BTreeMap<String, bool>,
    /// SNV-FR-08 / EDT-FR-NGCW: whether the legend of the diagram overlays is
    /// hidden. One value serves the syntax hints of the diagram editor overlay
    /// and the CALM details panel (EDT-FR-MSCV). `false` (the default) shows
    /// the legend, so a record written before this field existed shows it.
    pub diagram_legend_hidden: bool,
    /// SNV-FR-RKWD / DTV-FR-QOCA: the split of each Document tab between its
    /// document column and its discussion column, keyed by document id. Stored
    /// as given, like the per-file map.
    pub document_discussion_ratios: std::collections::BTreeMap<String, String>,
    /// SNV-FR-RKWD / DTV-FR-QOCA: whether each document's discussion column is
    /// hidden, keyed by document id. A document with no entry shows its column.
    pub document_discussion_hidden: std::collections::BTreeMap<String, bool>,
    /// SNV-FR-RKWD / OVW-FR-05: the vertical panel's active surface. `None`
    /// means none was saved, and the shell selects the Project panel.
    pub vertical_panel_surface: Option<String>,
    /// SNV-FR-RKWD / GIT-FR-SLKV: the section the Git panel shows. `None`
    /// means none was saved, and the panel shows Commits.
    pub git_section: Option<String>,
    /// SNV-FR-RKWD / RUN-FR-10: the section the Runs panel shows. `None`
    /// means none was saved, and the panel shows graduation.
    pub runs_section: Option<String>,
    /// SNV-FR-RKWD / SMP-FR-JVCU: the saved values a new map session starts
    /// from. `None` until the Map tab first saves.
    pub map_view: Option<MapViewPreferences>,
    /// SNV-FR-RKWD / DPN-FR-AREM: the Documents panel's filter text and the
    /// folders the user toggled. `None` until the panel first saves.
    pub documents_panel: Option<DocumentsPanelPreferences>,
    /// DSH-FR-LQRT / DSD-FR-ZBAK / PRL-FR-TVLZ: the saved view of the
    /// Dashboard. `None` until it first saves.
    pub factory_view: Option<FactoryViewPreferences>,
}

/// The saved view of the Dashboard. Every field is optional, and an absent
/// field means the default. This module stores the values as given; the shell
/// decides what is valid.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct FactoryViewPreferences {
    /// PRL-FR-YHJH: the selected component, or `None` for Program.
    pub component: Option<String>,
    /// WQU-FR-ZVNH: the work queue shows the features delivered outside the
    /// Factory.
    pub show_delivered_outside: Option<bool>,
    /// DSH-FR-LQRT: the messages up to this instant are behind the cut.
    pub conversation_cut: Option<String>,
    /// DSH-FR-LKHX: the author saw the messages up to this instant.
    pub conversation_read: Option<String>,
    /// WQU-FR-PBWO: `who` or `order`.
    pub queue_view: Option<String>,
    /// DSD-FR-ZBAK: the thing that the side shows.
    pub side: Option<DashboardSidePreferences>,
    /// DSD-FR-PXZR: the part of the width that the side takes.
    pub side_share: Option<f64>,
}

/// DSD-FR-ZBAK: the kind of a thing in the side, and the id of its subject.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DashboardSidePreferences {
    pub kind: String,
    pub id: Option<String>,
}

/// SMP-FR-JVCU: the saved view of the Map tab. Every field is optional, and an
/// absent field means the map default. This module stores the values as given;
/// the shell decides what is valid.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct MapViewPreferences {
    /// The active lens (`delivery` or `specifications`).
    pub lens: Option<String>,
    /// The **dependencies** toggle.
    pub show_deps: Option<bool>,
    /// The **gaps only** toggle.
    pub gaps_only: Option<bool>,
    /// The **unplanned** toggle.
    pub unplanned: Option<bool>,
    /// Whether the docked inspector is open.
    pub inspector_open: Option<bool>,
    /// Whether the Discussion column is hidden.
    pub discussion_hidden: Option<bool>,
    /// MIV-FR-QVSU: whether the properties column of the issue view is hidden.
    pub issue_properties_hidden: Option<bool>,
    /// MIV-FR-QVSU: whether the discussion column of the issue view shows.
    pub issue_discussion_shown: Option<bool>,
}

/// DPN-FR-AREM: the saved state of the Documents panel.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DocumentsPanelPreferences {
    /// The filter text.
    pub filter: String,
    /// The folders the user toggled, folder key to expanded. A folder with no
    /// entry starts expanded.
    pub folders: std::collections::BTreeMap<String, bool>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum VerticalPanelSide {
    #[default]
    Left,
    Right,
}

/// The bottom panel's active surface (SNV-FR-44 / SNV-FR-46).
///
/// Mirrors the frontend's `BottomSurface` union. Lowercase on the wire so the
/// two sides exchange the same three tokens.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum BottomSurface {
    #[default]
    Runs,
    Git,
    History,
}

/// PSS-FR-06: the open project's layout, read from the user-global per-project
/// slot. An empty slot key (no project open) selects the global default slot.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_layout_preferences(
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Option<LayoutPreferences>, String> {
    store.load_project_layout(&project.slot_key())
}

/// PSS-FR-06 / GSS-FR-17: persist the open project's layout. The value is
/// keyed by project, never by worktree, so a switch of active worktree reads
/// back exactly what was saved.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_layout_preferences(
    preferences: LayoutPreferences,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<(), String> {
    store.save_project_layout(&project.slot_key(), preferences)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_prefs() -> LayoutPreferences {
        LayoutPreferences {
            vertical_panel_fraction: 0.28,
            bottom_panel_height: 180.0,
            vertical_panel_side: VerticalPanelSide::Right,
            vertical_panel_collapsed: false,
            vertical_panel_hidden: false,
            bottom_panel_collapsed: true,
            bottom_panel_hidden: Some(false),
            bottom_panel_surface: BottomSurface::Git,
            main_window_outer_width: 1440.0,
            main_window_outer_height: 900.0,
            main_window_maximized: false,
            task_discussion_ratios: std::collections::BTreeMap::from([(
                "d1".to_string(),
                "chat70".to_string(),
            )]),
            task_discussion_hidden: std::collections::BTreeMap::from([("d1".to_string(), true)]),
            file_discussion_ratios: std::collections::BTreeMap::from([(
                "docs/README.md".to_string(),
                "doc70".to_string(),
            )]),
            file_discussion_hidden: std::collections::BTreeMap::from([(
                "src/main.rs".to_string(),
                true,
            )]),
            file_page_view: std::collections::BTreeMap::from([(
                "docs/README.md".to_string(),
                true,
            )]),
            diagram_legend_hidden: true,
            document_discussion_ratios: std::collections::BTreeMap::from([(
                "doc-1".to_string(),
                "doc70".to_string(),
            )]),
            document_discussion_hidden: std::collections::BTreeMap::from([(
                "doc-1".to_string(),
                true,
            )]),
            vertical_panel_surface: Some("changes".to_string()),
            git_section: Some("prs".to_string()),
            runs_section: Some("output".to_string()),
            map_view: Some(MapViewPreferences {
                lens: Some("specifications".to_string()),
                show_deps: Some(true),
                gaps_only: Some(false),
                unplanned: None,
                inspector_open: Some(false),
                discussion_hidden: Some(true),
                issue_properties_hidden: Some(true),
                issue_discussion_shown: Some(true),
            }),
            documents_panel: Some(DocumentsPanelPreferences {
                filter: "guide".to_string(),
                folders: std::collections::BTreeMap::from([("src:/docs".to_string(), false)]),
            }),
            factory_view: Some(FactoryViewPreferences {
                component: None,
                show_delivered_outside: Some(true),
                conversation_cut: Some("2026-12-26T18:10:00Z".to_string()),
                conversation_read: Some("2026-12-26T18:12:00Z".to_string()),
                queue_view: Some("order".to_string()),
                side: Some(DashboardSidePreferences {
                    kind: "milestone".to_string(),
                    id: Some("m1".to_string()),
                }),
                side_share: Some(0.45),
            }),
        }
    }

    #[test]
    fn layout_preferences_default_is_all_zero_and_left() {
        let p = LayoutPreferences::default();
        assert_eq!(p.vertical_panel_fraction, 0.0);
        assert_eq!(p.bottom_panel_height, 0.0);
        assert_eq!(p.vertical_panel_side, VerticalPanelSide::Left);
        assert!(!p.vertical_panel_collapsed);
        assert!(!p.vertical_panel_hidden);
        assert!(!p.bottom_panel_collapsed);
        assert_eq!(p.bottom_panel_hidden, None);
        assert_eq!(p.bottom_panel_surface, BottomSurface::Runs);
        assert_eq!(p.main_window_outer_width, 0.0);
        assert_eq!(p.main_window_outer_height, 0.0);
        assert!(!p.main_window_maximized);
        // SNV-FR-08 / DDS-FR-PNXR: a project nobody has split a task in holds
        // no ratio, and every task opens on the default split.
        assert!(p.task_discussion_ratios.is_empty());
        // SNV-FR-08 / DDS-FR-XQMF: and no task has had its discussion column
        // hidden, so every task opens on two columns.
        assert!(p.task_discussion_hidden.is_empty());
        // SNV-FR-08 / CMT-FR-30: no file holds a split or a hidden column, so
        // every file opens with its discussion column shown at the default.
        assert!(p.file_discussion_ratios.is_empty());
        assert!(p.file_discussion_hidden.is_empty());
        // SNV-FR-08 / PGV-FR-WQTB: and no file shows in the page view.
        assert!(p.file_page_view.is_empty());
    }

    #[test]
    fn layout_preferences_serializes_camelcase() {
        let json = serde_json::to_value(sample_prefs()).unwrap();
        // The frontend speaks camelCase — pin the wire contract.
        for key in [
            "verticalPanelFraction",
            "bottomPanelHeight",
            "verticalPanelSide",
            "verticalPanelCollapsed",
            "verticalPanelHidden",
            "bottomPanelCollapsed",
            "bottomPanelHidden",
            "bottomPanelSurface",
            "mainWindowOuterWidth",
            "mainWindowOuterHeight",
            "mainWindowMaximized",
            // SNV-FR-08 / DDS-FR-PNXR / DDS-FR-XQMF: the two per-task maps.
            // The names must match `src/types/worktree.ts` byte for byte — a
            // mismatch is dropped on save and absent on load, with no error.
            "draftDiscussionRatios",
            "draftDiscussionHidden",
            // SNV-FR-08 / CMT-FR-30: the two per-file maps, on the same terms.
            "fileDiscussionRatios",
            "fileDiscussionHidden",
            // SNV-FR-08 / PGV-FR-WQTB: the page view of each file.
            "filePageView",
            // SNV-FR-RKWD: the fields of the restored panels and views.
            "documentDiscussionRatios",
            "documentDiscussionHidden",
            "verticalPanelSurface",
            "gitSection",
            "runsSection",
            "mapView",
            "documentsPanel",
        ] {
            assert!(
                json.get(key).is_some(),
                "expected key {key:?} in serialized LayoutPreferences; got {json}"
            );
        }
    }

    #[test]
    fn layout_preferences_deserializes_from_js_shape() {
        let json = r#"{
            "verticalPanelFraction": 0.32,
            "bottomPanelHeight": 200.0,
            "verticalPanelSide": "left",
            "verticalPanelCollapsed": true,
            "verticalPanelHidden": false,
            "bottomPanelCollapsed": false,
            "bottomPanelHidden": true,
            "bottomPanelSurface": "history",
            "mainWindowOuterWidth": 1920.0,
            "mainWindowOuterHeight": 1080.0,
            "mainWindowMaximized": true,
            "draftDiscussionRatios": { "d-1": "doc70" },
            "draftDiscussionHidden": { "d-1": true, "d-4": false },
            "fileDiscussionRatios": { "docs/README.md": "chat70" },
            "fileDiscussionHidden": { "src/main.rs": true }
        }"#;
        let p: LayoutPreferences = serde_json::from_str(json).unwrap();
        assert_eq!(p.vertical_panel_fraction, 0.32);
        assert_eq!(p.bottom_panel_height, 200.0);
        assert_eq!(p.vertical_panel_side, VerticalPanelSide::Left);
        assert!(p.vertical_panel_collapsed);
        assert!(!p.vertical_panel_hidden);
        assert!(!p.bottom_panel_collapsed);
        assert_eq!(p.bottom_panel_hidden, Some(true));
        assert_eq!(p.bottom_panel_surface, BottomSurface::History);
        assert_eq!(p.main_window_outer_width, 1920.0);
        assert_eq!(p.main_window_outer_height, 1080.0);
        assert!(p.main_window_maximized);
        // SNV-FR-08 / DDS-FR-XQMF: whether each task's discussion column is
        // hidden arrives keyed by task id, beside the split ratio and not
        // inside it.
        assert_eq!(p.task_discussion_ratios.get("d-1").map(String::as_str), Some("doc70"));
        assert_eq!(p.task_discussion_hidden.get("d-1"), Some(&true));
        assert_eq!(p.task_discussion_hidden.get("d-4"), Some(&false));
        // SNV-FR-08 / CMT-FR-30: each file's split and hidden state arrive
        // keyed by the file's project-relative path.
        assert_eq!(
            p.file_discussion_ratios.get("docs/README.md").map(String::as_str),
            Some("chat70")
        );
        assert_eq!(p.file_discussion_hidden.get("src/main.rs"), Some(&true));
    }

    #[test]
    fn layout_preferences_roundtrips_through_json() {
        let original = sample_prefs();
        let json = serde_json::to_string(&original).unwrap();
        let decoded: LayoutPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn vertical_panel_side_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&VerticalPanelSide::Left).unwrap(), "\"left\"");
        assert_eq!(serde_json::to_string(&VerticalPanelSide::Right).unwrap(), "\"right\"");
    }

    #[test]
    fn vertical_panel_side_rejects_unknown() {
        assert!(serde_json::from_str::<VerticalPanelSide>("\"middle\"").is_err());
    }

    #[test]
    fn bottom_surface_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&BottomSurface::Runs).unwrap(), "\"runs\"");
        assert_eq!(serde_json::to_string(&BottomSurface::Git).unwrap(), "\"git\"");
        assert_eq!(serde_json::to_string(&BottomSurface::History).unwrap(), "\"history\"");
    }

    #[test]
    fn bottom_surface_rejects_unknown() {
        assert!(serde_json::from_str::<BottomSurface>("\"diagnostics\"").is_err());
    }

    /// A slot written before the bottom panel's surface was part of the record
    /// still loads, and reports the Runs default (RUN-FR-01) rather than
    /// failing the whole read and costing the author their panel width too.
    #[test]
    fn layout_preferences_defaults_bottom_surface_when_absent() {
        let json = r#"{ "verticalPanelFraction": 0.4 }"#;
        let p: LayoutPreferences = serde_json::from_str(json).unwrap();
        assert_eq!(p.vertical_panel_fraction, 0.4);
        assert_eq!(p.bottom_panel_surface, BottomSurface::Runs);
        assert_eq!(p.bottom_panel_hidden, None);
        // SNV-FR-08 / DDS-FR-XQMF: a record written before this field existed
        // reads back clean, and every task opens on two columns.
        assert!(p.task_discussion_hidden.is_empty());
        assert!(p.task_discussion_ratios.is_empty());
        // SNV-FR-08 / CMT-FR-30: and every file opens with its column shown.
        assert!(p.file_discussion_hidden.is_empty());
        assert!(p.file_discussion_ratios.is_empty());
    }

    /// The distinction the `Option` exists for: a record saved for an unrelated
    /// field must not read back as a decision to show the bottom panel.
    #[test]
    fn bottom_panel_hidden_distinguishes_unset_from_shown() {
        let unset: LayoutPreferences =
            serde_json::from_str(r#"{ "mainWindowMaximized": true }"#).unwrap();
        assert_eq!(unset.bottom_panel_hidden, None);
        let shown: LayoutPreferences =
            serde_json::from_str(r#"{ "bottomPanelHidden": false }"#).unwrap();
        assert_eq!(shown.bottom_panel_hidden, Some(false));
    }

    #[test]
    fn store_load_returns_none_when_empty() {
        let store = GlobalSettingsStore::in_memory();
        assert_eq!(store.load_project_layout("/p").unwrap(), None);
    }

    #[test]
    fn store_save_then_load_returns_payload() {
        let store = GlobalSettingsStore::in_memory();
        let prefs = sample_prefs();
        store.save_project_layout("/p", prefs.clone()).unwrap();
        assert_eq!(store.load_project_layout("/p").unwrap(), Some(prefs));
    }

    #[test]
    fn store_save_overwrites_previous() {
        let store = GlobalSettingsStore::in_memory();
        store.save_project_layout("/p", LayoutPreferences::default()).unwrap();
        let updated = sample_prefs();
        store.save_project_layout("/p", updated.clone()).unwrap();
        assert_eq!(store.load_project_layout("/p").unwrap(), Some(updated));
    }

    #[test]
    fn store_persists_new_main_window_fields_specifically() {
        // Regression guard for the SNV-FR-08 extension: the new main-window
        // fields must survive save/load round-trip.
        let store = GlobalSettingsStore::in_memory();
        let prefs = LayoutPreferences {
            main_window_outer_width: 1366.0,
            main_window_outer_height: 768.0,
            main_window_maximized: true,
            ..LayoutPreferences::default()
        };
        store.save_project_layout("/p", prefs).unwrap();
        let got = store.load_project_layout("/p").unwrap().unwrap();
        assert_eq!(got.main_window_outer_width, 1366.0);
        assert_eq!(got.main_window_outer_height, 768.0);
        assert!(got.main_window_maximized);
    }

    #[test]
    fn one_project_keeps_one_layout_across_every_worktree_of_its_repository() {
        // PSS-FR-06 / SNV-FR-08 / GSS-FR-17: the slot is keyed by the project's
        // identity anchor, and a worktree switch does not change that anchor —
        // so the shell's shape survives the switch untouched. Two distinct
        // projects still keep distinct layouts.
        let store = GlobalSettingsStore::in_memory();
        let prefs = sample_prefs();
        store.save_project_layout("/dev/acme", prefs.clone()).unwrap();

        // Whichever worktree is active, the key is the anchor, so the same
        // preferences read back.
        assert_eq!(store.load_project_layout("/dev/acme").unwrap(), Some(prefs));
        assert_eq!(
            store.load_project_layout("/dev/other").unwrap(),
            None,
            "a different project has its own slot"
        );
    }

    #[test]
    fn with_no_project_open_the_default_slot_is_used() {
        // PSS-FR-06: an empty slot key is the global default, so
        // the first project opened inherits a sensible layout.
        let store = GlobalSettingsStore::in_memory();
        let prefs = sample_prefs();
        store.save_project_layout("", prefs.clone()).unwrap();
        assert_eq!(store.load_project_layout("").unwrap(), Some(prefs));
        assert_eq!(
            store.load_project_layout("/dev/acme").unwrap(),
            None,
            "the default slot is not silently adopted as a project's own"
        );
    }

    #[test]
    fn save_layout_preferences_accepts_partial_main_window_only_payload() {
        // The walking-skeleton frontend may persist only the main-window
        // dimensions on first save (panel fields absent). `#[serde(default)]`
        // on `LayoutPreferences` lets the missing fields fall back to their
        // `Default::default()` values rather than failing deserialization.
        let json = r#"{
            "mainWindowOuterWidth": 1600,
            "mainWindowOuterHeight": 1000,
            "mainWindowMaximized": false
        }"#;
        let p: LayoutPreferences = serde_json::from_str(json).expect(
            "partial main-window-only payload must deserialize without missing-field errors",
        );
        assert_eq!(p.main_window_outer_width, 1600.0);
        assert_eq!(p.main_window_outer_height, 1000.0);
        assert!(!p.main_window_maximized);
        // Absent fields should default.
        assert_eq!(p.vertical_panel_fraction, 0.0);
        assert_eq!(p.bottom_panel_height, 0.0);
        assert_eq!(p.vertical_panel_side, VerticalPanelSide::Left);
        assert!(!p.vertical_panel_collapsed);
        assert!(!p.vertical_panel_hidden);
        assert!(!p.bottom_panel_collapsed);
        assert_eq!(p.bottom_panel_hidden, None);
    }

    #[test]
    fn save_layout_preferences_accepts_partial_panel_only_payload() {
        // Mirror of the above for the panel-only direction.
        let json = r#"{
            "verticalPanelFraction": 0.28,
            "bottomPanelHeight": 180,
            "verticalPanelSide": "right",
            "verticalPanelCollapsed": true,
            "verticalPanelHidden": false,
            "bottomPanelCollapsed": false,
            "bottomPanelHidden": true
        }"#;
        let p: LayoutPreferences = serde_json::from_str(json)
            .expect("partial panel-only payload must deserialize without missing-field errors");
        assert_eq!(p.vertical_panel_fraction, 0.28);
        assert_eq!(p.bottom_panel_height, 180.0);
        assert_eq!(p.vertical_panel_side, VerticalPanelSide::Right);
        assert!(p.vertical_panel_collapsed);
        assert_eq!(p.bottom_panel_hidden, Some(true));
        // Main window fields should default.
        assert_eq!(p.main_window_outer_width, 0.0);
        assert_eq!(p.main_window_outer_height, 0.0);
        assert!(!p.main_window_maximized);
    }

    // SNV-FR-08, GSS-FR-17, EDT-FR-NGCW, EDT-FR-MSCV: the legend state goes
    // through the per-project slot, and a record that does not hold it reads
    // as "shown".
    #[test]
    fn diagram_legend_state_round_trips_and_defaults_to_shown() {
        let store = GlobalSettingsStore::in_memory();
        let prefs =
            LayoutPreferences { diagram_legend_hidden: true, ..LayoutPreferences::default() };
        store.save_project_layout("/dev/acme", prefs).unwrap();
        let got = store.load_project_layout("/dev/acme").unwrap().unwrap();
        assert!(got.diagram_legend_hidden);

        let wire = serde_json::to_value(&got).unwrap();
        assert_eq!(wire["diagramLegendHidden"], serde_json::json!(true));

        let old: LayoutPreferences =
            serde_json::from_str(r#"{ "bottomPanelHeight": 180 }"#).unwrap();
        assert!(!old.diagram_legend_hidden, "an old record shows the legend");
    }

    // SNV-FR-RKWD, GSS-FR-QTRV, DTV-FR-QOCA, SMP-FR-JVCU, DPN-FR-AREM,
    // GIT-FR-SLKV, RUN-FR-10: the new fields survive a write of
    // `synthesis.toml` to disk and a fresh read, and a record that does not
    // hold them reads as the shell defaults.
    #[test]
    fn restored_panel_fields_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthesis.toml");
        let store = GlobalSettingsStore::with_path(path.clone());
        let prefs = sample_prefs();
        store.save_project_layout("/dev/acme", prefs.clone()).unwrap();
        let reloaded = GlobalSettingsStore::with_path(path);
        assert_eq!(reloaded.load_project_layout("/dev/acme").unwrap(), Some(prefs));

        let old: LayoutPreferences =
            serde_json::from_str(r#"{ "bottomPanelHeight": 180 }"#).unwrap();
        assert!(old.document_discussion_hidden.is_empty());
        assert_eq!(old.vertical_panel_surface, None);
        assert_eq!(old.git_section, None);
        assert_eq!(old.runs_section, None);
        assert_eq!(old.map_view, None);
        assert_eq!(old.documents_panel, None);
        // DSH-FR-LQRT: a record written before the Dashboard view existed reads
        // as no saved view.
        assert_eq!(old.factory_view, None);
    }

    // DSH-FR-LQRT, DSD-FR-ZBAK, DSD-FR-PXZR, WQU-FR-PBWO, PRL-FR-TVLZ: the view
    // of the Dashboard goes over the wire in camelCase. An absent field, and a
    // field of an older build, read as unset.
    #[test]
    fn factory_view_round_trips_in_camel_case() {
        let wire = serde_json::to_value(sample_prefs()).unwrap();
        assert_eq!(
            wire["factoryView"]["side"],
            serde_json::json!({ "kind": "milestone", "id": "m1" })
        );
        assert_eq!(wire["factoryView"]["queueView"], serde_json::json!("order"));
        assert_eq!(wire["factoryView"]["sideShare"], serde_json::json!(0.45));
        assert_eq!(
            wire["factoryView"]["conversationCut"],
            serde_json::json!("2026-12-26T18:10:00Z")
        );
        assert_eq!(wire["factoryView"]["showDeliveredOutside"], serde_json::json!(true));
        let read: LayoutPreferences = serde_json::from_str(
            r#"{ "factoryView": { "component": "server", "floorHidden": true } }"#,
        )
        .unwrap();
        let view = read.factory_view.unwrap();
        assert_eq!(view.component.as_deref(), Some("server"));
        assert_eq!(view.side, None);
        assert_eq!(view.conversation_cut, None);
        assert_eq!(view.show_delivered_outside, None);
    }

    #[test]
    fn layout_preference_command_functions_are_in_scope() {
        // Belt-and-braces compile-time reference: if either function is
        // renamed or removed, this test fails to compile (caught locally
        // before it can silently regress at runtime).
        let _load = load_layout_preferences;
        let _save = save_layout_preferences;
        // PPK-FR-12 re-show centering command (registered in generate_handler!).
        let _center = crate::window::center_picker;
    }
}
