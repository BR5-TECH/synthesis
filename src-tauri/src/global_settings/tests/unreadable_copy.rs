//! The copy of an unreadable `synthesis.toml` (GSS-FR-13, GSS-FR-TVIZ).
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

/// The entries beside the store whose name starts with
/// `synthesis.toml.unreadable-`.
fn copies(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name().unwrap().to_string_lossy().starts_with("synthesis.toml.unreadable-")
        })
        .collect()
}

// GSS-FR-13, GSS-FR-TVIZ: a malformed file is copied beside it, byte for
// byte, as `synthesis.toml.unreadable-YYYYMMDDTHHMMSSZ`, before the repair.
#[test]
fn a_malformed_store_is_copied_before_the_repair() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    let damaged = b"theme = \"dark\"\nthis is not valid toml = = =\n";
    std::fs::write(&path, damaged).unwrap();

    let store = GlobalSettingsStore::with_path(path.clone());

    assert_eq!(store.load_app_preferences().unwrap().theme, Theme::System);
    let found = copies(dir.path());
    assert_eq!(found.len(), 1, "one copy: {found:?}");
    assert_eq!(std::fs::read(&found[0]).unwrap(), damaged);
    let name = found[0].file_name().unwrap().to_string_lossy().into_owned();
    let stamp = name.strip_prefix("synthesis.toml.unreadable-").unwrap();
    assert_eq!(stamp.len(), 16, "YYYYMMDDTHHMMSSZ: {stamp}");
    assert!(stamp.ends_with('Z') && stamp.as_bytes()[8] == b'T', "{stamp}");
    assert!(
        stamp.chars().enumerate().all(|(i, c)| i == 8 || i == 15 || c.is_ascii_digit()),
        "{stamp}"
    );

    // The repair then writes the defaults over the original.
    store
        .save_app_preferences(AppPreferences { theme: Theme::Light, ..Default::default() })
        .unwrap();
    assert_eq!(std::fs::read(&found[0]).unwrap(), damaged, "the copy stays as it was");
}

// GSS-FR-13: a missing file gets no copy, and a readable one gets none.
#[test]
fn a_missing_or_readable_store_gets_no_copy() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    let store = GlobalSettingsStore::with_path(path.clone());
    store.save_app_preferences(AppPreferences::default()).unwrap();
    let _reloaded = GlobalSettingsStore::with_path(path);
    assert!(copies(dir.path()).is_empty());
}

// GSS-FR-TVIZ: the stamp is the UTC time in the form YYYYMMDDTHHMMSSZ.
#[test]
fn the_copy_stamp_is_the_compact_utc_form() {
    assert_eq!(
        crate::global_settings::unreadable_copy::compact_stamp_of("2026-11-28T10:20:30Z"),
        "20261128T102030Z"
    );
    assert_eq!(
        crate::global_settings::unreadable_copy::copy_path_for(
            Path::new("/a/synthesis.toml"),
            "20261128T102030Z"
        ),
        PathBuf::from("/a/synthesis.toml.unreadable-20261128T102030Z")
    );
}

// GSS-FR-TVIZ: while the copy fails, each save tries it again first, returns
// an error, and writes nothing. When the copy succeeds, the save writes.
#[test]
fn a_failed_copy_blocks_every_save_until_a_retry_succeeds() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    let damaged = b"not valid = = =\n";
    std::fs::write(&path, damaged).unwrap();
    let store = GlobalSettingsStore::with_path(path.clone());
    // A file stands where the folder of the copy must be, so the copy fails.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"not a folder").unwrap();
    let copy = blocker.join("synthesis.toml.unreadable-20261128T102030Z");
    *store.owed_copy.lock().unwrap() = Some(copy.clone());

    let first =
        store.save_app_preferences(AppPreferences { theme: Theme::Dark, ..Default::default() });
    let second = store.install_plugin("https://x/git-pr");

    assert!(first.expect_err("refused").contains("could not be copied"));
    assert!(second.is_err(), "each save is refused while the copy fails");
    assert_eq!(std::fs::read(&path).unwrap(), damaged, "nothing was written");
    assert_eq!(store.load_app_preferences().unwrap().theme, Theme::Dark, "reads answer");

    std::fs::remove_file(&blocker).unwrap();
    store
        .save_app_preferences(AppPreferences { theme: Theme::Light, ..Default::default() })
        .unwrap();

    assert_eq!(std::fs::read(&copy).unwrap(), damaged, "the retry made the copy");
    let reloaded = GlobalSettingsStore::with_path(path);
    assert_eq!(reloaded.load_app_preferences().unwrap().theme, Theme::Light);
}
