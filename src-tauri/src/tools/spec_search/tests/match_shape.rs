//! SPS-FR-10, SPS-FR-11, SPS-FR-12: the match's fields, its path, and its excerpt.

use super::*;

// ---------------------------------------------------------------------------
// SPS-FR-10 — the match's fields (SPS-FR-10)
// ---------------------------------------------------------------------------

#[test]
fn a_match_carries_exactly_path_excerpt_and_score() {
    let fixture = spec_project();
    let output = query(&fixture, "teardown", Some(1));
    let value = serde_json::to_value(&output.specifications[0]).unwrap();
    let object = value.as_object().expect("an object");

    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, vec!["excerpt", "path", "score"]);
}

// ---------------------------------------------------------------------------
// SPS-FR-11 — the path is read_file's argument unchanged (SPS-FR-11)
// ---------------------------------------------------------------------------

#[test]
fn a_matchs_path_is_accepted_by_the_read_tool_unchanged() {
    let fixture = spec_project();
    let output = query(&fixture, "teardown", Some(1));
    let path = &output.specifications[0].path;

    let root = fixture.app.state::<Bm25Indexer>().root().expect("mounted");
    let session = crate::tools::tests::agent_session(&fixture.app, &root, "sps-reader");
    let access = fixture
        .app
        .state::<crate::fs::FsAccessState>()
        .agent_session(&session)
        .expect("just opened");
    let text = crate::tools::file_read::read(
        &access,
        &crate::fs::RootFs::for_root(&root),
        &[],
        &crate::tools::file_read::ReadFileArgs { path: path.clone(), offset: None, limit: None },
    )
    .expect("the path a match reported is one read_file accepts (SPS-FR-11)");

    assert!(text.contains("teardown"), "the file behind the match");
}

// ---------------------------------------------------------------------------
// SPS-FR-12 — the excerpt is the passage as supplied (SPS-FR-12)
// ---------------------------------------------------------------------------

#[test]
fn the_excerpt_is_a_section_of_the_file_verbatim() {
    let fixture = spec_project();
    let output = query(&fixture, "teardown", Some(1));
    let matched = &output.specifications[0];

    let root = fixture.app.state::<Bm25Indexer>().root().expect("mounted");
    let on_disk = std::fs::read_to_string(root.join(&matched.path)).unwrap();

    // The place of the section, and then a contiguous span of the file.
    let (place, section) = matched.excerpt.split_once("\n\n").expect("a context line");
    assert_eq!(place, "teardown", "BMI-FR-IFYH: the heading above the section");
    let start = on_disk.find(section).expect("the rest is a span of the file (SPS-FR-12)");

    // A complete section is what rules out truncation: it runs from its own heading to
    // the next heading of any level (BMI-FR-05).
    assert!(section.starts_with('#'), "it begins at its heading: {section:?}");
    let rest = &on_disk[start + section.len()..];
    assert!(
        rest.is_empty() || rest.trim_start().starts_with('#'),
        "an excerpt runs to the next heading rather than to an arbitrary cut \
         (SPS-FR-12); it was followed by {:?}",
        &rest[..rest.len().min(60)],
    );
    assert!(
        matched.excerpt.len() < on_disk.len(),
        "an excerpt is one section rather than the whole file (SPS-FR-12)",
    );
}
