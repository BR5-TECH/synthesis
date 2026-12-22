//! The stored values of the open project behaviour. The switches of the record
//! (selection follows tab, notifications, and the commit action of the changes
//! panel) have no rule of their own, and `app_preferences.rs` tests them.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// ---- Open project behaviour (GSS-FR-OPBH) ----------------------------

// GSS-FR-OPBH: a value that is not one of the three reads as ask, and the rest
// of the record still decodes.
#[test]
fn an_unknown_open_project_behaviour_reads_as_ask() {
    for stored in [
        r#"openProjectBehaviour = "sideways""#,
        "openProjectBehaviour = 3",
        r#"openProjectBehaviour = ["new_tab"]"#,
        "openProjectBehaviour = { value = \"new_tab\" }",
    ] {
        let record = format!("theme = \"dark\"\n{stored}\n");
        let decoded: AppPreferences = toml::from_str(&record).unwrap();
        assert_eq!(decoded.open_project_behaviour, OpenProjectBehaviour::Ask, "{stored}");
        assert_eq!(decoded.theme, Theme::Dark, "{stored}");
    }
}

// GSS-FR-OPBH, GSS-FR-20: each value round-trips through the store, and the
// wire form is snake_case.
#[test]
fn open_project_behaviour_round_trips_through_the_store() {
    let store = GlobalSettingsStore::in_memory();
    for value in
        [OpenProjectBehaviour::ThisTab, OpenProjectBehaviour::NewTab, OpenProjectBehaviour::Ask]
    {
        let mut prefs = store.load_app_preferences().unwrap();
        prefs.open_project_behaviour = value;
        store.save_app_preferences(prefs).unwrap();
        assert_eq!(store.load_app_preferences().unwrap().open_project_behaviour, value);
    }
    // The stored form reads back as the same value, so no variant falls back
    // to ask on disk.
    for value in
        [OpenProjectBehaviour::ThisTab, OpenProjectBehaviour::NewTab, OpenProjectBehaviour::Ask]
    {
        let prefs = AppPreferences { open_project_behaviour: value, ..AppPreferences::default() };
        let stored = toml::to_string(&prefs).unwrap();
        let read: AppPreferences = toml::from_str(&stored).unwrap();
        assert_eq!(read.open_project_behaviour, value, "{stored}");
        let wire: AppPreferences =
            serde_json::from_value(serde_json::to_value(&prefs).unwrap()).unwrap();
        assert_eq!(wire.open_project_behaviour, value);
    }
    let json = serde_json::to_value(OpenProjectBehaviour::NewTab).unwrap();
    assert_eq!(json, serde_json::json!("new_tab"));
    let null: AppPreferences =
        serde_json::from_value(serde_json::json!({ "openProjectBehaviour": null })).unwrap();
    assert_eq!(null.open_project_behaviour, OpenProjectBehaviour::Ask);
}
