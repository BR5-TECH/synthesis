//! The wire vocabulary of the diff modes and of the search query mode. Their
//! defaults and their round trip are in `app_preferences.rs`.
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

// ---- Diff viewer modes (GSS-FR-24) -----------------------------------

#[test]
fn the_diff_viewer_modes_have_the_wire_vocabulary_the_frontend_speaks() {
    // camelCase keys, snake_case values. A typo here is a silent no-op
    // rather than a compile error, so it is pinned.
    let json = serde_json::to_value(AppPreferences {
        diff_visualization_mode: DiffVisualizationMode::SideBySide,
        diff_rendering_mode: DiffRenderingMode::Rich,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(json.get("diffVisualizationMode").unwrap(), "side_by_side");
    assert_eq!(json.get("diffRenderingMode").unwrap(), "rich");

    for (mode, wire) in [
        (DiffVisualizationMode::Unified, "unified"),
        (DiffVisualizationMode::SideBySide, "side_by_side"),
        (DiffVisualizationMode::Final, "final"),
    ] {
        assert_eq!(serde_json::to_value(mode).unwrap(), wire);
    }
    assert!(serde_json::from_str::<DiffVisualizationMode>("\"inline\"").is_err());
    assert!(serde_json::from_str::<DiffRenderingMode>("\"pretty\"").is_err());
}

#[test]
fn the_query_mode_speaks_the_same_wire_vocabulary_as_the_search_engine() {
    // GSS-FR-21 defers the literal modes themselves to SCC-FR-05, so the two
    // must decode from the identical strings — the preference is handed
    // straight back to `start_search` as its `mode`. `semantic` is the fourth
    // stored mode, and the literal engine has no such mode.
    for (mode, wire, literal) in [
        (SearchQueryMode::Semantic, "semantic", false),
        (SearchQueryMode::LiteralInsensitive, "literal_insensitive", true),
        (SearchQueryMode::SmartCase, "smart_case", true),
        (SearchQueryMode::Regex, "regex", true),
    ] {
        let text = format!("\"{wire}\"");
        assert_eq!(serde_json::to_value(mode).unwrap(), wire);
        assert_eq!(serde_json::from_str::<SearchQueryMode>(&text).unwrap(), mode, "{wire}");
        if literal {
            assert!(
                serde_json::from_str::<crate::search::SearchMode>(&text).is_ok(),
                "{wire} must also decode as a SearchMode"
            );
        }
    }
    assert!(serde_json::from_str::<SearchQueryMode>("\"fuzzy\"").is_err());
}
