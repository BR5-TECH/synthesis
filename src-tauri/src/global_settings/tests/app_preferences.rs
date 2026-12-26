//! The app preferences record as a whole: the defaults, the wire names, the
//! round trip through the file, and the repair of a malformed value.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

/// A record in which no field has its default value, so a write that drops a
/// field reads back a different record.
///
/// Every field is listed. A field added to the record does not compile here
/// until it has a value, and then fails the count of the wire names below.
fn every_field_changed() -> AppPreferences {
    AppPreferences {
        voice_hotkey: "Ctrl+Alt+B".into(),
        voice_hotkey_behaviour: VoiceHotkeyBehaviour::Toggle,
        voice_vad_silence_ms: 700,
        voice_vad_sensitivity: VoiceVadSensitivity::High,
        voice_input_mode: VoiceInputMode::Vad,
        voice_response_mode: VoiceResponseMode::Text,
        voice_response_chosen: true,
        voice_spoken_language: "ru".into(),
        voice_echo_cancellation: false,
        voice_input_device: Some(VoiceDevice { id: "in-1".into(), label: "USB Mic".into() }),
        voice_output_device: Some(VoiceDevice { id: "out-1".into(), label: "Desk".into() }),
        theme: Theme::Light,
        main_window_fullscreen: true,
        search_query_mode: SearchQueryMode::Regex,
        diff_visualization_mode: DiffVisualizationMode::SideBySide,
        diff_rendering_mode: DiffRenderingMode::Rich,
        changes_commit_action: ChangesCommitAction::CommitAndPush,
        notifications_enabled: false,
        selection_follows_tab: false,
        open_project_behaviour: OpenProjectBehaviour::NewTab,
        last_move_destination: "b01d".into(),
        docx_landscape_diagrams: true,
        docx_landscape_threshold_percent: 60,
        docx_margins_mm: DocxMarginsMm { top: 12, bottom: 13, left: 14, right: 15 },
        graduation_rail_width_fraction: 0.28,
        git_files_width_fraction: 0.37,
        hld_outline_width_px: 311,
        editor_zoom_percent: 137,
        editor_page_width_px: 1240,
        terminal_theme: TerminalThemePreference::Night,
        fonts: FontSettings {
            ui: FontRole {
                family: Some("Helvetica Neue".into()),
                size_px: Some(12.0),
                line_height: Some(1.4),
            },
            rich: FontRole {
                family: Some("Georgia".into()),
                size_px: Some(17.0),
                line_height: Some(1.8),
            },
            source: FontRole {
                family: Some("Fira Code".into()),
                size_px: Some(14.0),
                line_height: Some(1.6),
            },
        },
    }
}

// GSS-FR-04, GSS-FR-19, GSS-FR-21, GSS-FR-24, GSS-FR-25, GSS-FR-29,
// GSS-FR-32, GSS-FR-33, GSS-FR-34, GSS-FR-MSPQ, GSS-FR-TNXL, GSS-FR-KKYO,
// GSS-FR-UYXH, GSS-FR-FRBK, GSS-FR-OPBH, GSS-FR-JTZE, GSS-FR-TLHZ,
// GSS-FR-MGNV, GSS-FR-RHYJ, GSS-FR-KOAB, GSS-FR-WYHC, GSS-FR-IGHP,
// GSS-FR-THBY, GSS-FR-EKHX, GSS-FR-EJVZ: the wire name, the default, and a stored value of each field.
// The frontend reads camelCase names, and a typo in one is a silent no-op
// rather than a compile error. The record round-trips through JSON and TOML.
#[test]
fn each_field_has_its_wire_name_and_its_default() {
    use serde_json::json;
    let default = serde_json::to_value(AppPreferences::default()).unwrap();
    let changed = serde_json::to_value(every_field_changed()).unwrap();
    let rows = [
        ("theme", json!("system"), json!("light")),
        ("mainWindowFullscreen", json!(false), json!(true)),
        ("searchQueryMode", json!("semantic"), json!("regex")),
        ("diffVisualizationMode", json!("unified"), json!("side_by_side")),
        ("diffRenderingMode", json!("source"), json!("rich")),
        ("changesCommitAction", json!("commit"), json!("commit_and_push")),
        ("notificationsEnabled", json!(true), json!(false)),
        ("selectionFollowsTab", json!(true), json!(false)),
        ("openProjectBehaviour", json!("ask"), json!("new_tab")),
        ("lastMoveDestination", json!(""), json!("b01d")),
        ("docxLandscapeDiagrams", json!(false), json!(true)),
        ("docxLandscapeThresholdPercent", json!(75), json!(60)),
        (
            "docxMarginsMm",
            json!({ "top": 35, "bottom": 30, "left": 30, "right": 30 }),
            json!({ "top": 12, "bottom": 13, "left": 14, "right": 15 }),
        ),
        ("graduationRailWidthFraction", json!(0.20), json!(0.28)),
        ("gitFilesWidthFraction", json!(0.30), json!(0.37)),
        ("hldOutlineWidthPx", json!(264), json!(311)),
        ("editorZoomPercent", json!(100), json!(137)),
        ("editorPageWidthPx", json!(820), json!(1240)),
        ("terminalTheme", json!("app"), json!("night")),
        ("voiceHotkey", json!("Ctrl+Shift+Space"), json!("Ctrl+Alt+B")),
        ("voiceHotkeyBehaviour", json!("hold"), json!("toggle")),
        ("voiceVadSilenceMs", json!(1500), json!(700)),
        ("voiceVadSensitivity", json!("medium"), json!("high")),
        ("voiceInputMode", json!("ptt"), json!("vad")),
        ("voiceResponseMode", json!("voice"), json!("text")),
        ("voiceResponseChosen", json!(false), json!(true)),
        ("voiceSpokenLanguage", json!(""), json!("ru")),
        ("voiceEchoCancellation", json!(true), json!(false)),
        // No device is the system default. The field is then absent, and the
        // index answers null.
        ("voiceInputDevice", json!(null), json!({ "id": "in-1", "label": "USB Mic" })),
        ("voiceOutputDevice", json!(null), json!({ "id": "out-1", "label": "Desk" })),
        // GSS-FR-29: an unset value is absent from its role.
        (
            "fonts",
            json!({ "ui": {}, "rich": {}, "source": {} }),
            json!({
                "ui": { "family": "Helvetica Neue", "sizePx": 12.0, "lineHeight": 1.4 },
                "rich": { "family": "Georgia", "sizePx": 17.0, "lineHeight": 1.8 },
                "source": { "family": "Fira Code", "sizePx": 14.0, "lineHeight": 1.6 },
            }),
        ),
    ];
    assert_eq!(changed.as_object().unwrap().len(), rows.len(), "each field has a row");
    for (key, unset, stored) in &rows {
        assert_eq!(&default[*key], unset, "the default of {key}");
        assert_eq!(&changed[*key], stored, "the stored value of {key}");
    }
    // The reader turns an unknown sensitivity into the default, so a changed
    // name for the third value would pass without a sign.
    assert_eq!(json!(VoiceVadSensitivity::Low), json!("low"));

    let read: AppPreferences = serde_json::from_value(changed).unwrap();
    assert_eq!(read, every_field_changed());
    let stored = toml::to_string(&every_field_changed()).unwrap();
    assert_eq!(toml::from_str::<AppPreferences>(&stored).unwrap(), every_field_changed());
}

// GSS-FR-04, GSS-FR-13, GSS-FR-19, GSS-FR-20, GSS-FR-21, GSS-FR-24,
// GSS-FR-25, GSS-FR-29, GSS-FR-32, GSS-FR-33, GSS-FR-34, GSS-FR-MSPQ,
// GSS-FR-TNXL, GSS-FR-KKYO, GSS-FR-UYXH, GSS-FR-FRBK, GSS-FR-OPBH,
// GSS-FR-JTZE, GSS-FR-TLHZ, GSS-FR-MGNV, GSS-FR-RHYJ, GSS-FR-KOAB,
// GSS-FR-WYHC, GSS-FR-THBY, GSS-FR-EKHX: a record from an earlier build loads
// with each absent field at its default, and a key from a later build does not
// make it unreadable. `bool::default()` and `f64::default()` are the wrong
// answer for several fields: an upgrade would turn notifications off, or give
// a rail of no width. A fresh machine reads the same defaults.
#[test]
fn a_record_from_an_earlier_build_reads_each_absent_field_as_its_default() {
    let kept = AppPreferences {
        theme: Theme::Dark,
        main_window_fullscreen: true,
        search_query_mode: SearchQueryMode::Regex,
        notifications_enabled: false,
        selection_follows_tab: false,
        ..Default::default()
    };
    for (name, toml_text, json_text, expected) in [
        ("an empty record", "", "{}", AppPreferences::default()),
        (
            "unknown keys only",
            "future_flag = true\nnested = { x = 1 }\n",
            r#"{"future_flag": true, "nested": {"x": 1}}"#,
            AppPreferences::default(),
        ),
        (
            "a theme only",
            "theme = \"dark\"\n",
            r#"{"theme":"dark"}"#,
            AppPreferences { theme: Theme::Dark, ..Default::default() },
        ),
        (
            "some of the fields",
            "theme = \"dark\"\nmainWindowFullscreen = true\nsearchQueryMode = \"regex\"\n\
             notificationsEnabled = false\nselectionFollowsTab = false\n",
            r#"{"theme":"dark","mainWindowFullscreen":true,"searchQueryMode":"regex",
                "notificationsEnabled":false,"selectionFollowsTab":false}"#,
            kept,
        ),
    ] {
        assert_eq!(toml::from_str::<AppPreferences>(toml_text).unwrap(), expected, "{name}");
        assert_eq!(serde_json::from_str::<AppPreferences>(json_text).unwrap(), expected, "{name}");

        let dir = TempDir::new().unwrap();
        let path = dir.path().join("synthesis.toml");
        std::fs::write(&path, format!("[appPreferences]\n{toml_text}")).unwrap();
        let store = GlobalSettingsStore::with_path(path);
        assert_eq!(store.load_app_preferences().unwrap(), expected, "{name}, from the file");
    }
    let fresh = GlobalSettingsStore::in_memory();
    assert_eq!(fresh.load_app_preferences().unwrap(), AppPreferences::default());
}

/// The change that one editor makes to the record.
type Edit = fn(&mut AppPreferences);

// GSS-FR-04, GSS-FR-19, GSS-FR-20, GSS-FR-21, GSS-FR-24, GSS-FR-25,
// GSS-FR-29, GSS-FR-32, GSS-FR-33, GSS-FR-34, GSS-FR-MSPQ, GSS-FR-TNXL,
// GSS-FR-KKYO, GSS-FR-UYXH, GSS-FR-FRBK, GSS-FR-OPBH, GSS-FR-JTZE,
// GSS-FR-TLHZ, GSS-FR-MGNV, GSS-FR-RHYJ, GSS-FR-KOAB, GSS-FR-WYHC,
// GSS-FR-THBY, GSS-FR-EKHX, GLS-FR-14: each editor loads the record, changes its
// own field, and saves the whole record. The write changes that field and no other
// one, in the store and after a relaunch. The record is compared whole, so a
// field that a write drops fails here. The store uses a file, because only a
// real write shows that the sub-tables come after the scalar fields.
#[test]
fn a_whole_record_write_of_one_field_carries_every_other_field_through() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    let store = GlobalSettingsStore::with_path(path.clone());
    let mut expected = every_field_changed();
    store.save_app_preferences(expected.clone()).unwrap();

    let edits: &[(&str, Edit)] = &[
        ("no change", |_| {}),
        ("the theme", |p| p.theme = Theme::Dark),
        ("the full-screen flag", |p| p.main_window_fullscreen = false),
        ("the smart case query mode", |p| p.search_query_mode = SearchQueryMode::SmartCase),
        ("the literal query mode", |p| p.search_query_mode = SearchQueryMode::LiteralInsensitive),
        ("the diff view", |p| p.diff_visualization_mode = DiffVisualizationMode::Final),
        // The store does not decide whether the action is available now.
        ("the commit action", |p| p.changes_commit_action = ChangesCommitAction::Push),
        ("the notifications switch", |p| p.notifications_enabled = true),
        ("the tab switch", |p| p.selection_follows_tab = true),
        ("one font size", |p| p.fonts.ui.size_px = Some(15.0)),
        ("the output device, cleared", |p| p.voice_output_device = None),
        ("the rail width", |p| p.graduation_rail_width_fraction = 0.11),
        ("the files width", |p| p.git_files_width_fraction = 0.61),
        // The store bounds none of these values and does not check that a font
        // family is installed. The reader does (GLS-FR-19, GLS-FR-22,
        // GRH-FR-MCHQ, EZM-FR-HYQD, VOP-FR-DSNZ).
        ("a rail width out of range", |p| p.graduation_rail_width_fraction = 0.90),
        ("a files width out of range", |p| p.git_files_width_fraction = 0.92),
        ("an outline width out of range", |p| p.hld_outline_width_px = 900),
        ("a zoom out of range", |p| p.editor_zoom_percent = 900),
        ("a VAD silence out of range", |p| p.voice_vad_silence_ms = 90_000),
        ("the low VAD sensitivity", |p| p.voice_vad_sensitivity = VoiceVadSensitivity::Low),
        ("a font that is not installed", |p| {
            p.fonts.source.size_px = Some(400.0);
            p.fonts.source.family = Some("A Font Nobody Has".into());
        }),
    ];
    for (name, edit) in edits {
        let mut editing = store.load_app_preferences().unwrap();
        edit(&mut editing);
        store.save_app_preferences(editing).unwrap();
        edit(&mut expected);

        assert_eq!(store.load_app_preferences().unwrap(), expected, "{name}");
        let relaunched = GlobalSettingsStore::with_path(path.clone());
        assert_eq!(relaunched.load_app_preferences().unwrap(), expected, "{name}, relaunched");
    }
}

// GSS-FR-17, GSS-FR-19, GSS-FR-20, GSS-FR-24, GSS-FR-29, GSS-FR-33,
// GSS-FR-34, SNV-FR-08: the record is user-global. It is stored one time,
// outside the layout slot of each project, so each project reads the same
// values. A field of the record that someone adds to the layout fails here.
#[test]
fn the_record_is_user_global_and_no_layout_slot_holds_a_field_of_it() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    {
        let store = GlobalSettingsStore::with_path(path.clone());
        store.save_app_preferences(every_field_changed()).unwrap();
        for project in ["/dev/acme", "/dev/other"] {
            store
                .save_project_layout(project, crate::layout::LayoutPreferences::default())
                .unwrap();
            assert_eq!(store.load_app_preferences().unwrap(), every_field_changed(), "{project}");
        }
    }

    let relaunched = GlobalSettingsStore::with_path(path.clone());
    assert_eq!(relaunched.load_app_preferences().unwrap(), every_field_changed());
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("selectionFollowsTab").count(), 1, "stored one time: {text}");

    let layout = serde_json::to_value(crate::layout::LayoutPreferences::default()).unwrap();
    let record = serde_json::to_value(every_field_changed()).unwrap();
    for key in record.as_object().unwrap().keys() {
        assert!(layout.get(key).is_none(), "{key} must not be in the layout: {layout}");
    }
}

// GSS-FR-KOAB, GSS-FR-WYHC, GSS-FR-THBY, GSS-FR-EKHX: a voice value of another
// type, an unknown name, or a device text over the limit reads as the default,
// and the other fields of the file stay. The limit counts characters, and a
// text at the limit is kept.
#[test]
fn a_malformed_voice_value_reads_as_its_default_and_the_rest_stays() {
    let long = "x".repeat(VOICE_DEVICE_TEXT_LIMIT + 1);
    let at_limit = "y".repeat(VOICE_DEVICE_TEXT_LIMIT);
    let wide = "\u{00e9}".repeat(VOICE_DEVICE_TEXT_LIMIT);
    let device = |id: &str, label: &str| Some(VoiceDevice { id: id.into(), label: label.into() });
    let input =
        |id: &str, label: &str| format!("[voiceInputDevice]\nid = \"{id}\"\nlabel = \"{label}\"\n");
    for (name, stored, voice_input_device) in [
        ("a text silence", "voiceVadSilenceMs = \"soon\"\n".to_string(), None),
        ("a negative silence", "voiceVadSilenceMs = -4\n".to_string(), None),
        ("an unknown sensitivity", "voiceVadSensitivity = \"loud\"\n".to_string(), None),
        ("an unknown input mode", "voiceInputMode = \"shout\"\n".to_string(), None),
        ("a number as a response mode", "voiceResponseMode = 7\n".to_string(), None),
        ("a text choice flag", "voiceResponseChosen = \"yes\"\n".to_string(), None),
        ("a text echo flag", "voiceEchoCancellation = \"no\"\n".to_string(), None),
        ("a text device", "voiceInputDevice = \"usb\"\n".to_string(), None),
        ("a device with no label", "[voiceOutputDevice]\nid = \"b\"\n".to_string(), None),
        ("a number as an id", "[voiceInputDevice]\nid = 7\nlabel = \"Mic\"\n".to_string(), None),
        ("an id over the limit", input(&long, "Desk"), None),
        ("a label over the limit", input("a", &long), None),
        ("an output id over the limit", input(&long, "Desk").replace("Input", "Output"), None),
        ("an id at the limit", input(&at_limit, "Mic"), device(&at_limit, "Mic")),
        ("a wide label at the limit", input("a", &wide), device("a", &wide)),
    ] {
        let text = format!("theme = \"dark\"\neditorZoomPercent = 120\n{stored}");
        let read: AppPreferences = toml::from_str(&text).unwrap();
        let expected = AppPreferences {
            theme: Theme::Dark,
            editor_zoom_percent: 120,
            voice_input_device,
            ..Default::default()
        };
        assert_eq!(read, expected, "{name}");
    }
}

// GSS-FR-IGHP, GSS-FR-WYHC: a stored `text` counts only where the author chose
// it. An older record holds `text` and no choice, and reads as `voice`.
#[test]
fn a_text_response_mode_counts_only_where_the_author_chose_it() {
    use VoiceResponseMode::{Text, Voice};
    for (name, stored, read) in [
        ("an older record", "voiceResponseMode = \"text\"\n", Voice),
        ("not chosen", "voiceResponseMode = \"text\"\nvoiceResponseChosen = false\n", Voice),
        ("chosen", "voiceResponseMode = \"text\"\nvoiceResponseChosen = true\n", Text),
        ("voice", "voiceResponseMode = \"voice\"\nvoiceResponseChosen = true\n", Voice),
        ("nothing stored", "", Voice),
    ] {
        let dir = tempfile::TempDir::new().unwrap();
        let store = GlobalSettingsStore::with_path(dir.path().join("synthesis.toml"));
        store.save_app_preferences(toml::from_str(stored).unwrap()).unwrap();
        assert_eq!(store.load_app_preferences().unwrap().voice_response_mode, read, "{name}");
    }
}
