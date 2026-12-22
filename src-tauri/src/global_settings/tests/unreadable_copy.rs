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
// byte, as `synthesis.toml.unreadable-YYYYMMDDTHHMMSSZ`, before the repair. The
// store loads the defaults, and the next save makes the file readable again.
#[test]
fn a_malformed_store_is_copied_before_the_repair() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("synthesis.toml");
    let damaged = b"theme = \"dark\"\nthis is not valid toml = = =\n";
    std::fs::write(&path, damaged).unwrap();

    let store = GlobalSettingsStore::with_path(path.clone());

    assert_eq!(store.load_app_preferences().unwrap().theme, Theme::System);
    assert!(store.list_recent_projects().unwrap().is_empty());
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
    let reloaded = GlobalSettingsStore::with_path(path);
    assert_eq!(reloaded.load_app_preferences().unwrap().theme, Theme::Light);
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

/// The records of the diagnostic buffer at `level` with `message`, which
/// mention `needle`.
fn records(
    level: crate::logging::LogLevel,
    message: &str,
    needle: &str,
) -> Vec<crate::logging::LogRecord> {
    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": needle })).unwrap();
    crate::logging::BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.level == level && r.message == message)
        .collect()
}

// GSS-FR-13, GSS-FR-TVIZ: through load. A damaged store in a folder that
// cannot take a new file gets no copy, and the ERROR record names the kind of
// error. Each save is refused and writes nothing. When the folder can take the
// copy again, the next save makes the copy byte for byte, records its path,
// and then writes the defaults with the change.
#[cfg(unix)]
#[test]
fn a_copy_that_load_could_not_make_is_made_by_a_later_save() {
    if crate::fs::permission_probe::skip_without_enforcement(
        "a_copy_that_load_could_not_make_is_made_by_a_later_save",
        crate::fs::permission_probe::Injection::Write,
    ) {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let folder = dir.path().join("store");
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("synthesis.toml");
    let damaged = b"theme = \"dark\"\nnot valid toml = = =\n";
    std::fs::write(&path, damaged).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    let store = GlobalSettingsStore::with_path(path.clone());
    let loaded = store.load_app_preferences();
    let refused =
        store.save_app_preferences(AppPreferences { theme: Theme::Light, ..Default::default() });
    let copies_while_locked = copies(&folder);
    let bytes_while_locked = std::fs::read(&path).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(loaded.unwrap().theme, Theme::System, "reads answer the defaults");
    assert!(refused.expect_err("refused").contains("could not be copied"));
    assert!(copies_while_locked.is_empty(), "no copy: {copies_while_locked:?}");
    assert_eq!(bytes_while_locked, damaged, "nothing was written");
    let needle = folder.display().to_string();
    let failed = records(
        crate::logging::LogLevel::Error,
        "global settings could not copy the unreadable store",
        &needle,
    );
    assert!(!failed.is_empty(), "the failed copy is an ERROR record");
    assert_eq!(failed[0].fields.get("error_kind"), Some(&serde_json::json!("io")));

    store
        .save_app_preferences(AppPreferences { theme: Theme::Light, ..Default::default() })
        .unwrap();

    let found = copies(&folder);
    assert_eq!(found.len(), 1, "one copy: {found:?}");
    assert_eq!(std::fs::read(&found[0]).unwrap(), damaged, "byte for byte");
    let kept = records(
        crate::logging::LogLevel::Info,
        "global settings kept a copy of the unreadable store",
        &needle,
    );
    assert_eq!(kept.len(), 1, "the copy is an INFO record");
    assert_eq!(
        kept[0].fields.get("copy_path"),
        Some(&serde_json::json!(found[0].display().to_string()))
    );
    let reloaded = GlobalSettingsStore::with_path(path);
    assert_eq!(reloaded.load_app_preferences().unwrap().theme, Theme::Light);
    assert_eq!(copies(&folder).len(), 1, "a readable store gets no other copy");
}
