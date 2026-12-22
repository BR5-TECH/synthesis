//! The repair of a stored editor zoom level (GSS-FR-KKYO). The default, the
//! wire name, and the round trip are in `app_preferences.rs`.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// GSS-FR-KKYO: a value that is not a whole number, or that does not fit, reads as
// unset, and the other fields of the record stay. The file and the wire have the
// same rule. The frontend sends whole numbers only.
#[test]
fn editor_zoom_that_is_not_a_whole_level_reads_as_unset_and_the_rest_stays() {
    for (stored, expected) in [
        ("\"big\"", 100),
        ("1.5", 100),
        ("137.5", 100),
        ("true", 100),
        ("-20", 100),
        ("4294967296", 100),
        ("137", 137),
    ] {
        let text =
            format!("theme = \"dark\"\neditorZoomPercent = {stored}\nvoiceVadSilenceMs = 900\n");
        let json =
            format!(r#"{{"theme":"dark","editorZoomPercent":{stored},"voiceVadSilenceMs":900}}"#);
        for read in [
            toml::from_str::<AppPreferences>(&text).unwrap(),
            serde_json::from_str::<AppPreferences>(&json).unwrap(),
        ] {
            assert_eq!(read.editor_zoom_percent, expected, "stored {stored}");
            assert_eq!(read.theme, Theme::Dark, "stored {stored}");
            assert_eq!(read.voice_vad_silence_ms, 900, "stored {stored}");
        }
    }
}
