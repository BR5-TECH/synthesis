//! The repair of a stored page width of the document page (GSS-FR-UYXH). The
//! default, the wire name, and the round trip are in `app_preferences.rs`.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// GSS-FR-UYXH: a width out of 560 to 1800, or not a whole number, reads as
// 820, and the rest of the record still decodes. The limits themselves stay.
#[test]
fn a_page_width_out_of_range_reads_as_820() {
    for (stored, expected) in [
        ("559", 820),
        ("560", 560),
        ("1800", 1800),
        ("1801", 820),
        ("-5", 820),
        ("0", 820),
        ("\"1200\"", 820),
        ("1200.5", 820),
        ("1200", 1200),
    ] {
        let record = format!("theme = \"dark\"\neditorPageWidthPx = {stored}\n");
        let decoded: AppPreferences = toml::from_str(&record).unwrap();
        assert_eq!(decoded.editor_page_width_px, expected, "{stored}");
        assert_eq!(decoded.theme, Theme::Dark, "{stored}");
    }
}
