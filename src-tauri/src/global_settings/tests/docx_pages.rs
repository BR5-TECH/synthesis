//! The repair of a stored DOCX page setting (GSS-FR-TLHZ, GSS-FR-MGNV). The
//! defaults, the wire names, and the round trip are in `app_preferences.rs`.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// GSS-FR-TLHZ: a threshold out of 10 to 100, or not a whole number, reads as
// 75, and the rest of the record still decodes. The limits themselves stay.
#[test]
fn a_threshold_out_of_range_reads_as_75() {
    for (stored, expected) in [
        ("9", 75),
        ("10", 10),
        ("100", 100),
        ("101", 75),
        ("-5", 75),
        ("\"60\"", 75),
        ("60.5", 75),
        ("60", 60),
    ] {
        let record = format!("theme = \"dark\"\ndocxLandscapeThresholdPercent = {stored}\n");
        let decoded: AppPreferences = toml::from_str(&record).unwrap();
        assert_eq!(decoded.docx_landscape_threshold_percent, expected, "{stored}");
        assert_eq!(decoded.theme, Theme::Dark, "{stored}");
    }
}

// GSS-FR-MGNV: a side out of 5 to 60 mm, or not a whole number, reads as its
// default, and the other sides stay. A value that is not a table reads as the
// default margins.
#[test]
fn a_margin_out_of_range_reads_as_its_default_and_the_other_sides_stay() {
    let record = "docxMarginsMm = { top = 61, bottom = 4, left = \"x\", right = 12 }\n";
    let decoded: AppPreferences = toml::from_str(record).unwrap();
    assert_eq!(decoded.docx_margins_mm, DocxMarginsMm { top: 35, bottom: 30, left: 30, right: 12 });
    let record = "docxMarginsMm = { top = 5, bottom = 60 }\n";
    let decoded: AppPreferences = toml::from_str(record).unwrap();
    assert_eq!(decoded.docx_margins_mm, DocxMarginsMm { top: 5, bottom: 60, left: 30, right: 30 });
    let decoded: AppPreferences = toml::from_str("docxMarginsMm = 7\n").unwrap();
    assert_eq!(decoded.docx_margins_mm, DocxMarginsMm::default());
}
