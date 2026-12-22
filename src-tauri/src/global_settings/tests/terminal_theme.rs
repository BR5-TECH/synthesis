//! The stored values of the Terminal theme (GSS-FR-FRBK). The default, the
//! wire name, and the round trip are in `app_preferences.rs`.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// GSS-FR-FRBK: each of the six values reads back as stored.
#[test]
fn terminal_theme_reads_each_value() {
    for (stored, want) in [
        ("app", TerminalThemePreference::App),
        ("paper", TerminalThemePreference::Paper),
        ("sand", TerminalThemePreference::Sand),
        ("mist", TerminalThemePreference::Mist),
        ("night", TerminalThemePreference::Night),
        ("ember", TerminalThemePreference::Ember),
    ] {
        let read: AppPreferences =
            toml::from_str(&format!("terminalTheme = \"{stored}\"\n")).unwrap();
        assert_eq!(read.terminal_theme, want, "stored {stored}");
    }
}

// GSS-FR-FRBK: a missing or unknown value reads as `app`, and the other fields
// of the file stay.
#[test]
fn unknown_terminal_theme_reads_as_app_and_the_rest_stays() {
    for stored in ["\"neon\"", "\"Night\"", "3", "true"] {
        let text = format!("theme = \"dark\"\nterminalTheme = {stored}\neditorZoomPercent = 120\n");
        let read: AppPreferences = toml::from_str(&text).unwrap();
        assert_eq!(read.terminal_theme, TerminalThemePreference::App, "stored {stored}");
        assert_eq!(read.theme, Theme::Dark);
        assert_eq!(read.editor_zoom_percent, 120);
    }
}
