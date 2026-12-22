//! The font settings of the typographic roles. The defaults, the round trip,
//! and the values that the store does not bound are in `app_preferences.rs`.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// ---- Typographic roles' font settings (GSS-FR-29 / GSS-FR-20) ---------

#[test]
fn the_font_settings_wire_shape_is_the_one_the_appearance_section_reads() {
    // The frontend speaks camelCase, and a typo in a wire key is a silent
    // no-op rather than a compile error. An unset field is *absent* from
    // the payload rather than null, which is what lets the Appearance
    // section tell "never chosen" from "chosen and then cleared".
    let json = serde_json::to_value(AppPreferences {
        fonts: FontSettings {
            source: FontRole {
                family: Some("Fira Code".into()),
                size_px: Some(14.0),
                line_height: Some(1.7),
            },
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    let source = json.get("fonts").unwrap().get("source").unwrap();
    assert_eq!(source.get("family").unwrap(), "Fira Code");
    assert_eq!(source.get("sizePx").and_then(|v| v.as_f64()), Some(14.0));
    assert_eq!(source.get("lineHeight").and_then(|v| v.as_f64()), Some(1.7));
    let ui = json.get("fonts").unwrap().get("ui").unwrap();
    assert!(ui.get("family").is_none(), "an unset field is absent, not null");

    let decoded: AppPreferences = serde_json::from_str(
        r#"{"theme":"dark","fonts":{"rich":{"family":"Georgia","sizePx":16.5}}}"#,
    )
    .unwrap();
    assert_eq!(decoded.fonts.rich.family.as_deref(), Some("Georgia"));
    assert_eq!(decoded.fonts.rich.size_px, Some(16.5));
    assert_eq!(
        decoded.fonts.rich.line_height, None,
        "each of the three fields is independently unset (GSS-FR-29)"
    );
    assert_eq!(decoded.fonts.ui.family, None);
}

#[test]
fn a_malformed_fonts_table_repairs_to_defaults_rather_than_panicking() {
    // GSS-FR-13. The one place this record's new shape can cost
    // an existing install: a type-mismatched scalar inside `fonts` is a hard
    // deserialisation error, not a defaulted field, so a hand-edited or
    // half-written file must repair rather than bring the store down. Each
    // case below is a different way the sub-table can be wrong.
    for malformed in [
        // A size that is not a number.
        "[appPreferences]\ntheme = \"dark\"\n[appPreferences.fonts.ui]\nsizePx = \"big\"\n",
        // A role that is a scalar where a table belongs.
        "[appPreferences]\ntheme = \"dark\"\nfonts = { ui = \"Inter\" }\n",
        // `fonts` itself the wrong shape entirely.
        "[appPreferences]\ntheme = \"dark\"\nfonts = 3\n",
        // Truncated mid-table, as an interrupted write leaves it.
        "[appPreferences]\ntheme = \"dark\"\n[appPreferences.fonts.source]\nfamily = ",
    ] {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("synthesis.toml");
        std::fs::write(&path, malformed).unwrap();

        let store = GlobalSettingsStore::with_path(path.clone());
        let prefs = store.load_app_preferences().unwrap();
        assert_eq!(
            prefs.fonts,
            FontSettings::default(),
            "a malformed record repairs to defaults: {malformed:?}"
        );

        // And the repaired defaults are what the next save persists, so the
        // store recovers rather than re-reading the broken file forever.
        store.save_app_preferences(prefs).unwrap();
        let reloaded = GlobalSettingsStore::with_path(path);
        assert_eq!(reloaded.load_app_preferences().unwrap().fonts, FontSettings::default());
    }
}
