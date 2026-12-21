//! The app preferences record: the theme and the main-window full-screen flag.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// ---- Store: app preferences (GSS-FR-04) ----------------------------

#[test]
fn store_app_preferences_default_is_system() {
    let store = GlobalSettingsStore::in_memory();
    assert_eq!(store.load_app_preferences().unwrap().theme, Theme::System);
}

#[test]
fn store_app_preferences_save_then_load_roundtrip() {
    let store = GlobalSettingsStore::in_memory();
    store
        .save_app_preferences(AppPreferences { theme: Theme::Dark, ..Default::default() })
        .unwrap();
    assert_eq!(store.load_app_preferences().unwrap().theme, Theme::Dark);
}

// ---- Main-window full-screen flag (GSS-FR-19 / GSS-FR-20) ------------

#[test]
fn app_preferences_default_to_system_theme_and_not_fullscreen() {
    // GSS-FR-04, GSS-FR-19, GSS-FR-21, GSS-FR-24, GSS-FR-25, GSS-FR-29, GSS-FR-32, GSS-FR-33, GSS-FR-34: an unwritten record reads back as both defaults.
    let p = AppPreferences::default();
    assert_eq!(p.theme, Theme::System);
    assert!(!p.main_window_fullscreen, "GSS-FR-19: the flag defaults to false when unset");
    assert_eq!(
        p.search_query_mode,
        SearchQueryMode::Semantic,
        "GSS-FR-21: the query mode defaults to semantic"
    );
    let store = GlobalSettingsStore::in_memory();
    let loaded = store.load_app_preferences().unwrap();
    assert_eq!(loaded.theme, Theme::System);
    assert!(!loaded.main_window_fullscreen);
    assert_eq!(loaded.search_query_mode, SearchQueryMode::Semantic);
}

#[test]
fn search_query_mode_round_trips_the_semantic_mode() {
    // GSS-FR-21: `semantic` is one of the four stored modes, and a stored
    // literal mode reads back as written rather than as the new default.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthesis.toml");
    let store = GlobalSettingsStore::with_path(path.clone());
    store
        .save_app_preferences(AppPreferences {
            search_query_mode: SearchQueryMode::Semantic,
            ..Default::default()
        })
        .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("searchQueryMode = \"semantic\""), "{text}");
    store
        .save_app_preferences(AppPreferences {
            search_query_mode: SearchQueryMode::LiteralInsensitive,
            ..Default::default()
        })
        .unwrap();
    let reloaded = GlobalSettingsStore::with_path(path);
    assert_eq!(
        reloaded.load_app_preferences().unwrap().search_query_mode,
        SearchQueryMode::LiteralInsensitive
    );
}

#[test]
fn app_preferences_wire_shape_carries_the_fullscreen_flag() {
    // The frontend speaks camelCase — pin the wire key, since a typo here
    // is a silent no-op rather than a compile error.
    let json = serde_json::to_value(AppPreferences {
        theme: Theme::Dark,
        main_window_fullscreen: true,
        search_query_mode: SearchQueryMode::SmartCase,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(json.get("theme").unwrap(), "dark");
    assert_eq!(json.get("mainWindowFullscreen").and_then(|v| v.as_bool()), Some(true));

    let decoded: AppPreferences =
        serde_json::from_str(r#"{"theme":"light","mainWindowFullscreen":true}"#).unwrap();
    assert_eq!(decoded.theme, Theme::Light);
    assert!(decoded.main_window_fullscreen);
}

#[test]
fn a_record_written_before_the_fullscreen_flag_existed_still_loads() {
    // GSS-FR-13: an existing synthesis.toml carries only `theme`. It must
    // load with the new field defaulted rather than erroring — otherwise
    // every existing install boots to a repaired (empty) store.
    let decoded: AppPreferences = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
    assert_eq!(decoded.theme, Theme::Dark);
    assert!(!decoded.main_window_fullscreen);

    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    std::fs::write(&path, "[appPreferences]\ntheme = \"dark\"\n").unwrap();
    let store = GlobalSettingsStore::with_path(path);
    let loaded = store.load_app_preferences().unwrap();
    assert_eq!(loaded.theme, Theme::Dark);
    assert!(!loaded.main_window_fullscreen);
}

#[test]
fn fullscreen_flag_survives_a_relaunch_and_is_not_per_project() {
    // GSS-FR-19: the flag round-trips through disk, and because it lives on
    // the app-preferences record rather than in a per-project slot, it reads
    // back the same whichever project is open.
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    {
        let store = GlobalSettingsStore::with_path(path.clone());
        store
            .save_app_preferences(AppPreferences {
                theme: Theme::Dark,
                main_window_fullscreen: true,
                search_query_mode: SearchQueryMode::LiteralInsensitive,
                ..Default::default()
            })
            .unwrap();
        // Two projects with their own layout slots — neither carries the flag.
        store
            .save_project_layout(
                "/dev/acme",
                crate::layout::LayoutPreferences {
                    vertical_panel_fraction: 0.2,
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .save_project_layout(
                "/dev/other",
                crate::layout::LayoutPreferences {
                    vertical_panel_fraction: 0.4,
                    ..Default::default()
                },
            )
            .unwrap();
    }

    let reloaded = GlobalSettingsStore::with_path(path);
    let prefs = reloaded.load_app_preferences().unwrap();
    assert_eq!(prefs.theme, Theme::Dark);
    assert!(prefs.main_window_fullscreen, "the flag must survive a relaunch");
    // The per-project slots differ in layout but say nothing about
    // full-screen — one user-global answer serves both projects.
    assert_eq!(
        reloaded.load_project_layout("/dev/acme").unwrap().unwrap().vertical_panel_fraction,
        0.2,
    );
    assert_eq!(
        reloaded.load_project_layout("/dev/other").unwrap().unwrap().vertical_panel_fraction,
        0.4,
    );
}

// GSS-FR-20, GSS-FR-34, GSS-FR-QDNV: every editor of the record leaves the
// others' fields standing.
#[test]
fn a_whole_record_write_of_one_field_carries_the_other_through() {
    // GSS-FR-20: the Appearance section saves a theme change
    // while full-screen is set, then the shell saves a full-screen change.
    // Neither write may drop the other's field.
    let store = GlobalSettingsStore::in_memory();
    store
        .save_app_preferences(AppPreferences {
            voice_hotkey: String::new(),
            voice_hotkey_behaviour: Default::default(),
            voice_vad_silence_ms: 700,
            voice_vad_sensitivity: VoiceVadSensitivity::High,
            // Non-default for the same reason (GSS-FR-WYHC).
            voice_input_mode: VoiceInputMode::Vad,
            voice_response_mode: VoiceResponseMode::Voice,
            voice_spoken_language: "ru".to_string(),
            // Non-default for the same reason (GSS-FR-THBY, GSS-FR-EKHX).
            voice_echo_cancellation: false,
            voice_input_device: Some(VoiceDevice { id: "in-1".into(), label: "USB Mic".into() }),
            voice_output_device: Some(VoiceDevice { id: "out-1".into(), label: "Desk".into() }),
            theme: Theme::System,
            main_window_fullscreen: true,
            search_query_mode: SearchQueryMode::Regex,
            diff_visualization_mode: DiffVisualizationMode::SideBySide,
            diff_rendering_mode: DiffRenderingMode::Rich,
            changes_commit_action: ChangesCommitAction::CommitAndPush,
            // Set to the NON-default so a write that silently dropped it
            // would read back as `true` and pass a weaker assertion.
            notifications_enabled: false,
            // Non-default for the same reason (GSS-FR-33).
            selection_follows_tab: false,
            // Non-default for the same reason (GSS-FR-OPBH).
            open_project_behaviour: OpenProjectBehaviour::NewTab,
            // Non-default for the same reason (GSS-FR-JTZE, GSS-FR-TLHZ,
            // GSS-FR-MGNV).
            docx_landscape_diagrams: true,
            docx_landscape_threshold_percent: 60,
            docx_margins_mm: DocxMarginsMm { top: 12, bottom: 13, left: 14, right: 15 },
            // Non-default for the same reason (GSS-FR-34): a write that
            // dropped it would read back at 0.20 and pass a weaker
            // assertion than the one below.
            graduation_rail_width_fraction: 0.28,
            // Non-default for the same reason (GSS-FR-QDNV).
            graduation_paths_width_fraction: 0.44,
            // Non-default for the same reason (GSS-FR-MSPQ).
            git_files_width_fraction: 0.37,
            // Non-default for the same reason (GSS-FR-TNXL).
            hld_outline_width_px: 311,
            // Non-default for the same reason (GSS-FR-KKYO).
            editor_zoom_percent: 137,
            // Non-default for the same reason (GSS-FR-UYXH).
            editor_page_width_px: 1240,
            terminal_theme: TerminalThemePreference::Night,
            // Listed exhaustively rather than defaulted: this test is the
            // canary for GSS-FR-20, so a field added to the record without
            // a carry-through assertion below must fail to compile here.
            fonts: FontSettings {
                rich: FontRole {
                    family: Some("Georgia".into()),
                    size_px: Some(17.0),
                    line_height: Some(1.8),
                },
                ..Default::default()
            },
        })
        .unwrap();

    // Appearance edits `theme`, supplying the loaded `main_window_fullscreen`.
    let mut editing = store.load_app_preferences().unwrap();
    editing.theme = Theme::Dark;
    store.save_app_preferences(editing).unwrap();
    let after_theme = store.load_app_preferences().unwrap();
    assert_eq!(after_theme.theme, Theme::Dark);
    assert!(
        after_theme.main_window_fullscreen,
        "a theme write must not clear the full-screen flag"
    );

    // The shell leaves full-screen, supplying the loaded `theme`.
    let mut editing = store.load_app_preferences().unwrap();
    editing.main_window_fullscreen = false;
    store.save_app_preferences(editing).unwrap();
    let after_fullscreen = store.load_app_preferences().unwrap();
    assert!(!after_fullscreen.main_window_fullscreen);
    assert_eq!(after_fullscreen.voice_input_mode, VoiceInputMode::Vad);
    assert_eq!(after_fullscreen.voice_response_mode, VoiceResponseMode::Voice);
    assert!(!after_fullscreen.voice_echo_cancellation);
    assert_eq!(after_fullscreen.voice_input_device.as_ref().unwrap().label, "USB Mic");
    assert_eq!(after_fullscreen.voice_output_device.as_ref().unwrap().id, "out-1");
    assert_eq!(after_fullscreen.theme, Theme::Dark, "a full-screen write must not reset the theme");
    // GSS-FR-20 / GSS-FR-21: neither write may disturb the query mode.
    assert_eq!(
        after_fullscreen.search_query_mode,
        SearchQueryMode::Regex,
        "a theme or full-screen write must not reset the query mode"
    );

    // And the search input's own write leaves the other two alone.
    let mut editing = store.load_app_preferences().unwrap();
    editing.search_query_mode = SearchQueryMode::SmartCase;
    store.save_app_preferences(editing).unwrap();
    let after_mode = store.load_app_preferences().unwrap();
    assert_eq!(after_mode.search_query_mode, SearchQueryMode::SmartCase);
    assert_eq!(after_mode.theme, Theme::Dark);
    assert!(!after_mode.main_window_fullscreen);
    // GSS-FR-20 / GSS-FR-24: and none of those three writes disturbed the
    // two modes a Diff tab owns.
    assert_eq!(after_mode.diff_visualization_mode, DiffVisualizationMode::SideBySide);
    assert_eq!(after_mode.diff_rendering_mode, DiffRenderingMode::Rich);

    // A Diff tab's own write leaves everything else alone in turn.
    let mut editing = store.load_app_preferences().unwrap();
    editing.diff_visualization_mode = DiffVisualizationMode::Final;
    store.save_app_preferences(editing).unwrap();
    let after_diff = store.load_app_preferences().unwrap();
    assert_eq!(after_diff.diff_visualization_mode, DiffVisualizationMode::Final);
    assert_eq!(after_diff.theme, Theme::Dark);
    assert_eq!(after_diff.search_query_mode, SearchQueryMode::SmartCase);
    assert!(!after_diff.main_window_fullscreen);
    assert_eq!(
        after_diff.diff_rendering_mode,
        DiffRenderingMode::Rich,
        "a visualization write must not reset the rendering mode"
    );
    // GSS-FR-20 / GSS-FR-25: and none of those writes disturbed the action
    // the Changes panel owns.
    assert_eq!(
        after_diff.changes_commit_action,
        ChangesCommitAction::CommitAndPush,
        "no other editor's write may reset the selected commit action"
    );
    // GSS-FR-20 / GSS-FR-29: nor the three roles' font settings, which the
    // Appearance section owns.
    assert_eq!(
        after_diff.fonts.rich.family.as_deref(),
        Some("Georgia"),
        "no other editor's write may reset a typographic role"
    );
    assert_eq!(after_diff.fonts.rich.size_px, Some(17.0));
    assert_eq!(after_diff.fonts.rich.line_height, Some(1.8));
    // GSS-FR-20 / GSS-FR-JTZE / GSS-FR-TLHZ / GSS-FR-MGNV: nor the DOCX page
    // settings, which the Documents section owns.
    assert!(after_diff.docx_landscape_diagrams);
    assert_eq!(after_diff.docx_landscape_threshold_percent, 60);
    assert_eq!(
        after_diff.docx_margins_mm,
        DocxMarginsMm { top: 12, bottom: 13, left: 14, right: 15 }
    );
    // GSS-FR-20 / GSS-FR-32: nor the notifications switch, which the
    // Notifications section owns. It was written `false` above, so a write
    // that dropped the field would read back `true` (its default) here.
    assert!(
        !after_diff.notifications_enabled,
        "no other editor's write may re-enable notifications"
    );
    // GSS-FR-20 / GSS-FR-33: nor the selection-follows-tab switch, which the
    // Navigation section owns. Written `false` above, so a write that
    // dropped the field would read back `true` (its default) here.
    assert!(
        !after_diff.selection_follows_tab,
        "no other editor's write may re-enable selection-follows-tab"
    );
    // GSS-FR-20 / GSS-FR-OPBH: nor the open project behaviour.
    assert_eq!(
        after_diff.open_project_behaviour,
        OpenProjectBehaviour::NewTab,
        "no other editor's write may reset the open project behaviour"
    );
    // GSS-FR-20 / GSS-FR-34: nor the graduation rail's width, which the
    // Runs panel's graduation section owns. Written `0.28` above, so a
    // write that dropped the field would read back `0.20` (its default).
    assert_eq!(
        after_diff.graduation_rail_width_fraction, 0.28,
        "no other editor's write may reset the graduation rail's width"
    );

    // And the switch's own write leaves every one of them alone in turn.
    let mut editing = store.load_app_preferences().unwrap();
    editing.notifications_enabled = true;
    store.save_app_preferences(editing).unwrap();
    let after_switch = store.load_app_preferences().unwrap();
    assert!(after_switch.notifications_enabled);
    assert_eq!(after_switch.theme, Theme::Dark);
    assert_eq!(after_switch.search_query_mode, SearchQueryMode::SmartCase);
    assert_eq!(after_switch.diff_visualization_mode, DiffVisualizationMode::Final);
    assert_eq!(after_switch.diff_rendering_mode, DiffRenderingMode::Rich);
    assert_eq!(after_switch.changes_commit_action, ChangesCommitAction::CommitAndPush);
    assert_eq!(after_switch.fonts.rich.family.as_deref(), Some("Georgia"));
    assert!(
        !after_switch.selection_follows_tab,
        "the notifications write must not disturb the Navigation switch"
    );

    // GSS-FR-20 / GSS-FR-33: and the Navigation switch's own write leaves
    // every other field alone, which is the last of the record's editors.
    let mut editing = store.load_app_preferences().unwrap();
    editing.selection_follows_tab = true;
    store.save_app_preferences(editing).unwrap();
    let after_follow = store.load_app_preferences().unwrap();
    assert!(after_follow.selection_follows_tab);
    assert_eq!(after_follow.theme, Theme::Dark);
    assert_eq!(after_follow.search_query_mode, SearchQueryMode::SmartCase);
    assert_eq!(after_follow.diff_visualization_mode, DiffVisualizationMode::Final);
    assert_eq!(after_follow.diff_rendering_mode, DiffRenderingMode::Rich);
    assert_eq!(after_follow.changes_commit_action, ChangesCommitAction::CommitAndPush);
    assert!(after_follow.notifications_enabled);
    assert_eq!(after_follow.fonts.rich.family.as_deref(), Some("Georgia"));
    assert_eq!(after_follow.graduation_rail_width_fraction, 0.28);
    assert_eq!(after_follow.graduation_paths_width_fraction, 0.44);
    assert_eq!(after_follow.git_files_width_fraction, 0.37);
    assert_eq!(after_follow.hld_outline_width_px, 311);
    assert_eq!(after_follow.editor_zoom_percent, 137);
    assert_eq!(after_follow.editor_page_width_px, 1240);
    assert_eq!(after_follow.terminal_theme, TerminalThemePreference::Night);

    // GSS-FR-20 / GSS-FR-34: and the graduation section's own write is the
    // last editor, leaving every other field of the record alone in turn.
    let mut editing = store.load_app_preferences().unwrap();
    editing.graduation_rail_width_fraction = 0.11;
    store.save_app_preferences(editing).unwrap();
    let after_rail = store.load_app_preferences().unwrap();
    assert_eq!(after_rail.graduation_rail_width_fraction, 0.11);
    assert_eq!(after_rail.graduation_paths_width_fraction, 0.44);
    assert_eq!(after_rail.theme, Theme::Dark);
    assert_eq!(after_rail.search_query_mode, SearchQueryMode::SmartCase);
    assert_eq!(after_rail.diff_visualization_mode, DiffVisualizationMode::Final);
    assert_eq!(after_rail.diff_rendering_mode, DiffRenderingMode::Rich);
    assert_eq!(after_rail.changes_commit_action, ChangesCommitAction::CommitAndPush);
    assert!(after_rail.notifications_enabled);
    assert!(after_rail.selection_follows_tab);
    assert_eq!(after_rail.fonts.rich.family.as_deref(), Some("Georgia"));
    assert_eq!(after_rail.fonts.rich.size_px, Some(17.0));
    assert!(
        !after_rail.main_window_fullscreen,
        "a rail-width write must disturb none of the record's other editors"
    );

    // GSS-FR-20 / GSS-FR-QDNV: the run region's paths-column write is an
    // editor too. Compared whole, so a field it drops fails here.
    let mut editing = store.load_app_preferences().unwrap();
    editing.graduation_paths_width_fraction = 0.52;
    store.save_app_preferences(editing).unwrap();
    let after_paths = store.load_app_preferences().unwrap();
    assert_eq!(
        after_paths,
        AppPreferences { graduation_paths_width_fraction: 0.52, ..after_rail.clone() },
        "a paths-width write must disturb none of the record's other editors"
    );

    // GSS-FR-20 / GSS-FR-MSPQ: the Git panel's files-column write is an editor
    // too. Compared whole, so a field it drops fails here.
    let mut editing = store.load_app_preferences().unwrap();
    editing.git_files_width_fraction = 0.61;
    store.save_app_preferences(editing).unwrap();
    assert_eq!(
        store.load_app_preferences().unwrap(),
        AppPreferences { git_files_width_fraction: 0.61, ..after_paths.clone() },
        "a files-width write must disturb none of the record's other editors"
    );
}

// ---- Push-to-Talk (GSS-FR-RHYJ) ------------------------------

#[test]
fn voice_preferences_default_for_a_record_from_an_earlier_build() {
    // GSS-FR-RHYJ: a record with no such fields reads back with the defaults.
    let read: AppPreferences = toml::from_str("theme = \"dark\"\n").unwrap();
    assert_eq!(read.voice_hotkey, "Ctrl+Shift+Space");
    assert_eq!(read.voice_hotkey_behaviour, VoiceHotkeyBehaviour::Hold);
    assert_eq!(AppPreferences::default().voice_hotkey, "Ctrl+Shift+Space");
}

#[test]
fn voice_preferences_survive_a_write_of_another_field() {
    // GSS-FR-RHYJ, GSS-FR-20: both fields go through the whole-record write.
    let store = GlobalSettingsStore::in_memory();
    let prefs = AppPreferences {
        voice_hotkey: "Ctrl+Alt+B".into(),
        voice_hotkey_behaviour: VoiceHotkeyBehaviour::Toggle,
        ..Default::default()
    };
    store.save_app_preferences(prefs).unwrap();
    let held = store.load_app_preferences().unwrap();
    assert_eq!(held.voice_hotkey, "Ctrl+Alt+B");
    assert_eq!(held.voice_hotkey_behaviour, VoiceHotkeyBehaviour::Toggle);
}

// ---- VAD settings (GSS-FR-KOAB) -------------------------------

#[test]
fn vad_settings_default_for_a_record_from_an_earlier_build() {
    // GSS-FR-KOAB: a record with no such fields reads back with the defaults.
    let read: AppPreferences = toml::from_str("theme = \"dark\"\n").unwrap();
    assert_eq!(read.voice_vad_silence_ms, 1500);
    assert_eq!(read.voice_vad_sensitivity, VoiceVadSensitivity::Medium);
    assert_eq!(AppPreferences::default().voice_vad_silence_ms, 1500);
}

#[test]
fn a_vad_setting_of_the_wrong_type_reads_as_unset_and_the_rest_of_the_file_stays() {
    // GSS-FR-KOAB: a bad value does not reset the other fields of the file.
    let read: AppPreferences = toml::from_str(
        "theme = \"dark\"\nvoiceVadSilenceMs = \"soon\"\nvoiceVadSensitivity = \"loud\"\n",
    )
    .unwrap();
    assert_eq!(read.theme, Theme::Dark);
    assert_eq!(read.voice_vad_silence_ms, 1500);
    assert_eq!(read.voice_vad_sensitivity, VoiceVadSensitivity::Medium);

    let negative: AppPreferences = toml::from_str("voiceVadSilenceMs = -4\n").unwrap();
    assert_eq!(negative.voice_vad_silence_ms, 1500);
}

#[test]
fn vad_settings_survive_a_write_of_another_field() {
    // GSS-FR-KOAB, GSS-FR-04, GSS-FR-20: a caller that edits another field carries
    // both fields through, and they reach the file.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthesis.toml");
    let store = GlobalSettingsStore::with_path(path.clone());
    let prefs = AppPreferences {
        voice_vad_silence_ms: 2300,
        voice_vad_sensitivity: VoiceVadSensitivity::Low,
        ..Default::default()
    };
    store.save_app_preferences(prefs).unwrap();
    let mut editing = store.load_app_preferences().unwrap();
    editing.theme = Theme::Dark;
    store.save_app_preferences(editing).unwrap();

    let held = GlobalSettingsStore::with_path(path).load_app_preferences().unwrap();
    assert_eq!(held.theme, Theme::Dark);
    assert_eq!(held.voice_vad_silence_ms, 2300);
    assert_eq!(held.voice_vad_sensitivity, VoiceVadSensitivity::Low);
}

#[test]
fn a_stored_value_out_of_range_is_returned_as_stored() {
    // GSS-FR-KOAB: the store does not clamp. The reader does
    // (`VOP-voice-ai-providers.md` VOP-FR-DSNZ).
    let read: AppPreferences = toml::from_str("voiceVadSilenceMs = 90000\n").unwrap();
    assert_eq!(read.voice_vad_silence_ms, 90000);
}

// ---- Voice modes (GSS-FR-WYHC) -------------------------------

// GSS-FR-WYHC: a record with no such fields reads back with `ptt` and `text`.
#[test]
fn voice_modes_default_to_push_to_talk_and_text() {
    let read: AppPreferences = toml::from_str("theme = \"dark\"\n").unwrap();
    assert_eq!(read.voice_input_mode, VoiceInputMode::Ptt);
    assert_eq!(read.voice_response_mode, VoiceResponseMode::Text);
    assert_eq!(AppPreferences::default().voice_input_mode, VoiceInputMode::Ptt);
    assert_eq!(AppPreferences::default().voice_response_mode, VoiceResponseMode::Text);
}

// GSS-FR-WYHC: an unknown value reads as the default, and the other fields of the
// file stay.
#[test]
fn an_unknown_voice_mode_reads_as_the_default_and_the_rest_stays() {
    let read: AppPreferences = toml::from_str(
        "theme = \"dark\"\nvoiceInputMode = \"shout\"\nvoiceResponseMode = 7\nvoiceVadSilenceMs = 900\n",
    )
    .unwrap();
    assert_eq!(read.theme, Theme::Dark);
    assert_eq!(read.voice_vad_silence_ms, 900);
    assert_eq!(read.voice_input_mode, VoiceInputMode::Ptt);
    assert_eq!(read.voice_response_mode, VoiceResponseMode::Text);
}

// GSS-FR-WYHC: the wire names of the two fields and of their values.
#[test]
fn voice_modes_have_their_wire_names() {
    let prefs = AppPreferences {
        voice_input_mode: VoiceInputMode::Vad,
        voice_response_mode: VoiceResponseMode::Voice,
        ..Default::default()
    };
    let json = serde_json::to_value(&prefs).unwrap();
    assert_eq!(json["voiceInputMode"], "vad");
    assert_eq!(json["voiceResponseMode"], "voice");
    let back: AppPreferences = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
    assert_eq!(back, prefs);
}

// GSS-FR-WYHC, GSS-FR-04, GSS-FR-20: a write of another field carries both modes
// through the whole-record write.
#[test]
fn voice_modes_survive_a_write_of_another_field() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthesis.toml");
    let store = GlobalSettingsStore::with_path(path.clone());
    let prefs = AppPreferences {
        voice_input_mode: VoiceInputMode::Vad,
        voice_response_mode: VoiceResponseMode::Voice,
        ..Default::default()
    };
    store.save_app_preferences(prefs).unwrap();
    let mut editing = store.load_app_preferences().unwrap();
    editing.theme = Theme::Dark;
    store.save_app_preferences(editing).unwrap();

    let held = GlobalSettingsStore::with_path(path).load_app_preferences().unwrap();
    assert_eq!(held.theme, Theme::Dark);
    assert_eq!(held.voice_input_mode, VoiceInputMode::Vad);
    assert_eq!(held.voice_response_mode, VoiceResponseMode::Voice);
}

// ---- Audio devices and echo cancellation (GSS-FR-EKHX, GSS-FR-THBY) ----

// GSS-FR-EKHX, GSS-FR-THBY: a record from an earlier build reads back with the
// system default devices and echo cancellation on.
#[test]
fn audio_devices_default_to_the_system_and_echo_cancellation_to_on() {
    let read: AppPreferences = toml::from_str("theme = \"dark\"\n").unwrap();
    assert_eq!(read.voice_input_device, None);
    assert_eq!(read.voice_output_device, None);
    assert!(read.voice_echo_cancellation);
    assert!(AppPreferences::default().voice_echo_cancellation);
}

// GSS-FR-EKHX, GSS-FR-THBY: a value of another shape, or a text over the limit,
// reads as the default, and the other fields of the file stay.
#[test]
fn a_malformed_device_or_echo_flag_reads_as_the_default_and_the_rest_stays() {
    let long = "x".repeat(VOICE_DEVICE_TEXT_LIMIT + 1);
    let read: AppPreferences = toml::from_str(&format!(
        "theme = \"dark\"\nvoiceEchoCancellation = \"no\"\nvoiceVadSilenceMs = 900\n\
         voiceInputDevice = \"usb\"\n\
         [voiceOutputDevice]\nid = \"{long}\"\nlabel = \"Desk\"\n"
    ))
    .unwrap();
    assert_eq!(read.theme, Theme::Dark);
    assert_eq!(read.voice_vad_silence_ms, 900);
    assert!(read.voice_echo_cancellation);
    assert_eq!(read.voice_input_device, None);
    assert_eq!(read.voice_output_device, None);
}

// GSS-FR-EKHX: a text at the limit is kept.
#[test]
fn a_device_text_at_the_limit_is_kept() {
    let id = "y".repeat(VOICE_DEVICE_TEXT_LIMIT);
    let read: AppPreferences =
        toml::from_str(&format!("[voiceInputDevice]\nid = \"{id}\"\nlabel = \"Mic\"\n")).unwrap();
    assert_eq!(read.voice_input_device, Some(VoiceDevice { id, label: "Mic".into() }));
}

// GSS-FR-EKHX, GSS-FR-THBY: the wire names, and a TOML round trip with both
// devices set, which puts the sub-tables after the scalar fields.
#[test]
fn audio_devices_have_their_wire_names_and_round_trip() {
    let prefs = AppPreferences {
        voice_echo_cancellation: false,
        voice_input_device: Some(VoiceDevice { id: "a".into(), label: "USB Mic".into() }),
        voice_output_device: Some(VoiceDevice { id: "b".into(), label: "Desk".into() }),
        ..Default::default()
    };
    let json = serde_json::to_value(&prefs).unwrap();
    assert_eq!(json["voiceEchoCancellation"], false);
    assert_eq!(json["voiceInputDevice"]["label"], "USB Mic");
    assert_eq!(json["voiceOutputDevice"]["id"], "b");
    let back: AppPreferences = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
    assert_eq!(back, prefs);
    let none = serde_json::to_value(AppPreferences::default()).unwrap();
    assert!(none.get("voiceInputDevice").is_none_or(|v| v.is_null()));
}

// GSS-FR-EKHX, GSS-FR-20: a write of another field carries the devices through.
#[test]
fn audio_devices_survive_a_write_of_another_field() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthesis.toml");
    let store = GlobalSettingsStore::with_path(path.clone());
    store
        .save_app_preferences(AppPreferences {
            voice_echo_cancellation: false,
            voice_input_device: Some(VoiceDevice { id: "a".into(), label: "USB Mic".into() }),
            ..Default::default()
        })
        .unwrap();
    let mut editing = store.load_app_preferences().unwrap();
    editing.theme = Theme::Dark;
    store.save_app_preferences(editing).unwrap();

    let held = GlobalSettingsStore::with_path(path).load_app_preferences().unwrap();
    assert_eq!(held.theme, Theme::Dark);
    assert!(!held.voice_echo_cancellation);
    assert_eq!(held.voice_input_device.unwrap().label, "USB Mic");
    assert_eq!(held.voice_output_device, None);
}

// GSS-FR-EKHX: a label over the limit, a table with no label, and an id that is
// not a string each read as the system default. The limit counts characters.
#[test]
fn a_device_of_another_shape_reads_as_the_system_default() {
    let long = "x".repeat(VOICE_DEVICE_TEXT_LIMIT + 1);
    let read: AppPreferences = toml::from_str(&format!(
        "[voiceInputDevice]\nid = \"a\"\nlabel = \"{long}\"\n[voiceOutputDevice]\nid = \"b\"\n"
    ))
    .unwrap();
    assert_eq!(read.voice_input_device, None);
    assert_eq!(read.voice_output_device, None);
    let read: AppPreferences =
        toml::from_str("[voiceInputDevice]\nid = 7\nlabel = \"Mic\"\n").unwrap();
    assert_eq!(read.voice_input_device, None);
    let wide = "\u{00e9}".repeat(VOICE_DEVICE_TEXT_LIMIT);
    let read: AppPreferences =
        toml::from_str(&format!("[voiceInputDevice]\nid = \"a\"\nlabel = \"{wide}\"\n")).unwrap();
    assert_eq!(read.voice_input_device.map(|d| d.label), Some(wide));
}
