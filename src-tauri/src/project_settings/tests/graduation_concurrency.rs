//! The graduation concurrency limit (PSS-FR-JRWC, PSS-FR-KMBT, PSS-FR-FHQU,
//! PSS-FR-ZVSD).
//!
//! One part of `../tests/mod.rs`, which holds the fixtures these run against.

use super::*;

fn root(dir: &TempDir) -> crate::fs::RootFs {
    crate::fs::RootFs::for_root(dir.path())
}

fn write_raw(dir: &TempDir, body: &str) {
    std::fs::create_dir_all(dir.path().join(".synthesis")).unwrap();
    std::fs::write(dir.path().join(".synthesis").join("project.toml"), body).unwrap();
}

fn stored(dir: &TempDir) -> toml::Table {
    let text = std::fs::read_to_string(dir.path().join(".synthesis").join("project.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

fn limit_of(dir: &TempDir) -> GraduationConcurrency {
    load_project_config_from(&root(dir))
        .expect("config")
        .graduation_concurrency_limit
        .expect("a read always names the limit")
}

fn save(dir: &TempDir, limit: Option<GraduationConcurrency>) {
    save_project_config_to(
        &root(dir),
        ProjectConfig { graduation_concurrency_limit: limit, ..Default::default() },
    )
    .expect("saved");
}

// PSS-FR-JRWC: the limit is one where the project configures none.
// PSS-FR-KMBT: a stored positive integer is read as it is, also one that the
// Graduation section does not list and a very large one, on the terms the seam
// reads it. A stored integer below one, a value that is not an integer, and a
// text other than `unlimited` are repaired to one.
// PSS-FR-LGKY: a limit stored only under the earlier stream key is read on the
// same terms, and the current key wins where both keys are stored.
#[test]
fn a_read_names_the_limit_that_the_store_holds() {
    let one = GraduationConcurrency::Limited(1);
    for (stored, expected) in [
        ("", one),
        ("graduationConcurrencyLimit = 3", GraduationConcurrency::Limited(3)),
        ("graduationConcurrencyLimit = 99999999999", GraduationConcurrency::Limited(u32::MAX)),
        ("graduationConcurrencyLimit = 0", one),
        ("graduationConcurrencyLimit = -1", one),
        ("graduationConcurrencyLimit = 1.5", one),
        ("graduationConcurrencyLimit = \"two\"", one),
        ("graduationConcurrencyLimit = \"Unlimited\"", one),
        ("graduationConcurrencyLimit = true", one),
        ("graduationConcurrencyLimit = [2]", one),
        ("streamConcurrencyLimit = 3", GraduationConcurrency::Limited(3)),
        ("streamConcurrencyLimit = 0", one),
        ("streamConcurrencyLimit = \"many\"", one),
        (
            "streamConcurrencyLimit = 3\ngraduationConcurrencyLimit = 2",
            GraduationConcurrency::Limited(2),
        ),
        (
            "streamConcurrencyLimit = 3\ngraduationConcurrencyLimit = \"unlimited\"",
            GraduationConcurrency::Unlimited,
        ),
    ] {
        let dir = TempDir::new().unwrap();
        write_raw(&dir, &format!("{stored}\n"));
        assert_eq!(limit_of(&dir), expected, "{stored:?}");
    }
    // A project with no `project.toml` at all.
    assert_eq!(limit_of(&TempDir::new().unwrap()), one);
}

// PSS-FR-JRWC: a configured limit is read back as it was written.
// PSS-FR-FHQU: `unlimited` is stored as the named text, and an integer below one
// is written as one, so the store never holds a limit nothing could start under.
#[test]
fn a_saved_limit_is_stored_in_its_form_and_reads_back() {
    for (saved, stored_as, read) in [
        (
            GraduationConcurrency::limited(4),
            toml::Value::Integer(4),
            GraduationConcurrency::Limited(4),
        ),
        (
            GraduationConcurrency::Unlimited,
            toml::Value::String("unlimited".to_string()),
            GraduationConcurrency::Unlimited,
        ),
        (
            GraduationConcurrency::Limited(0),
            toml::Value::Integer(1),
            GraduationConcurrency::Limited(1),
        ),
    ] {
        let dir = TempDir::new().unwrap();
        save(&dir, Some(saved));
        let held = stored(&dir);
        assert_eq!(held.get("graduationConcurrencyLimit"), Some(&stored_as), "{saved:?}");
        assert_eq!(limit_of(&dir), read, "{saved:?}");
    }
}

// PSS-FR-ZVSD, PSS-FR-KMBT: a payload that names no limit leaves the stored one
// as it stands, the unlimited value and an integer the Graduation section does
// not list included.
#[test]
fn a_write_that_names_no_limit_leaves_the_stored_limit_alone() {
    for limit in [GraduationConcurrency::Unlimited, GraduationConcurrency::Limited(3)] {
        let dir = TempDir::new().unwrap();
        save(&dir, Some(limit));
        save_project_config_to(
            &root(&dir),
            ProjectConfig { line_endings: LineEndings::Crlf, ..Default::default() },
        )
        .expect("saved");
        assert_eq!(limit_of(&dir), limit);
    }
    let parsed: ProjectConfig = serde_json::from_str(r#"{"lineEndings":"lf"}"#).unwrap();
    assert_eq!(parsed.graduation_concurrency_limit, None, "absent says nothing");
}

// PSS-FR-ZVSD: writing the limit carries the other project-public sections
// through unchanged.
#[test]
fn writing_the_limit_carries_the_other_sections_through() {
    let dir = TempDir::new().unwrap();
    save_project_config_to(
        &root(&dir),
        ProjectConfig {
            line_endings: LineEndings::Crlf,
            draft_template: Some("# Template".to_string()),
            ..Default::default()
        },
    )
    .expect("saved");
    save(&dir, Some(GraduationConcurrency::limited(8)));
    let config = load_project_config_from(&root(&dir)).expect("config");
    assert_eq!(config.draft_template.as_deref(), Some("# Template"));
}

// PSS-FR-FHQU: the limit crosses the seam as an integer or as the text
// `unlimited`, an integer below one is read as one, and a text that is neither is
// refused.
#[test]
fn the_limit_crosses_the_seam_as_an_integer_or_the_named_text() {
    let json = |limit| {
        serde_json::to_value(ProjectConfig {
            graduation_concurrency_limit: Some(limit),
            ..Default::default()
        })
        .unwrap()["graduationConcurrencyLimit"]
            .clone()
    };
    assert_eq!(json(GraduationConcurrency::Limited(2)), serde_json::json!(2));
    assert_eq!(json(GraduationConcurrency::Unlimited), serde_json::json!("unlimited"));
    let parsed: ProjectConfig =
        serde_json::from_str(r#"{"graduationConcurrencyLimit":"unlimited"}"#).unwrap();
    assert_eq!(parsed.graduation_concurrency_limit, Some(GraduationConcurrency::Unlimited));
    let parsed: ProjectConfig =
        serde_json::from_str(r#"{"graduationConcurrencyLimit":-4}"#).unwrap();
    assert_eq!(parsed.graduation_concurrency_limit, Some(GraduationConcurrency::Limited(1)));
    assert!(
        serde_json::from_str::<ProjectConfig>(r#"{"graduationConcurrencyLimit":"many"}"#).is_err()
    );
}

// GRD-FR-KKKN: a finite limit permits a claim only while slots are free, and
// `unlimited` always does.
#[test]
fn a_limit_permits_a_claim_only_while_a_slot_is_free() {
    let two = GraduationConcurrency::limited(2);
    assert!(two.permits(1));
    assert!(!two.permits(2));
    assert!(!two.permits(5), "a limit lowered below the usage permits nothing");
    assert!(GraduationConcurrency::Unlimited.permits(1_000));
    assert!(!GraduationConcurrency::Unlimited.is_full(1_000));
}

// PSS-FR-LGKY: a save that names a limit stores it under the current key and
// removes the earlier stream key.
#[test]
fn a_save_that_names_a_limit_removes_the_earlier_stream_key() {
    let dir = TempDir::new().unwrap();
    write_raw(&dir, "streamConcurrencyLimit = 3\n");
    save(&dir, Some(GraduationConcurrency::limited(4)));
    let table = stored(&dir);
    assert_eq!(table.get("graduationConcurrencyLimit"), Some(&toml::Value::Integer(4)));
    assert!(table.get("streamConcurrencyLimit").is_none());
    assert_eq!(limit_of(&dir), GraduationConcurrency::Limited(4));
}

// PSS-FR-LGKY, PSS-FR-ZVSD: a save that names no limit leaves both keys as they
// stand, so the earlier value is still the limit afterwards.
#[test]
fn a_save_that_names_no_limit_leaves_the_earlier_stream_key_alone() {
    let dir = TempDir::new().unwrap();
    write_raw(&dir, "streamConcurrencyLimit = 3\n");
    save(&dir, None);
    let table = stored(&dir);
    assert_eq!(table.get("streamConcurrencyLimit"), Some(&toml::Value::Integer(3)));
    assert!(table.get("graduationConcurrencyLimit").is_none());
    assert_eq!(limit_of(&dir), GraduationConcurrency::Limited(3));
}
