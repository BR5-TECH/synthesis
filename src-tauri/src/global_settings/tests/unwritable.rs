//! A store that cannot write: its folder cannot be created, so no guarded
//! access over it can be built (GSS-FR-OTOZ).
//!
//! One part of `mod.rs`, which holds the imports and the helpers these use.

use super::*;

/// The `ERROR` records the diagnostic buffer holds with `message`, which
/// mention `needle`.
fn errors(message: &str, needle: &str) -> Vec<crate::logging::LogRecord> {
    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": needle })).unwrap();
    crate::logging::BUFFER
        .query(&filter, None, 5000)
        .expect("a page")
        .records
        .into_iter()
        .filter(|r| r.level == crate::logging::LogLevel::Error && r.message == message)
        .collect()
}

// GSS-FR-OTOZ: a store whose folder cannot be created records why, and every
// save returns an error. Nothing is written, and the best-effort recents
// append still answers.
#[test]
fn a_store_whose_folder_cannot_be_created_refuses_every_save() {
    let dir = TempDir::new().unwrap();
    // A file stands where the store's folder must be, so it cannot be made.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"not a folder").unwrap();
    let folder = blocker.join("store");
    let store = GlobalSettingsStore::with_path(folder.join("synthesis.toml"));

    let needle = folder.display().to_string();
    assert_eq!(
        errors("global settings could not create the store folder", &needle).len(),
        1,
        "the bootstrap failure is an ERROR record"
    );

    let saved =
        store.save_app_preferences(AppPreferences { theme: Theme::Dark, ..Default::default() });
    let reason = saved.expect_err("the save is refused");
    assert!(reason.contains("cannot be created"), "the reason names the cause: {reason}");
    assert!(store.install_plugin("https://x/git-pr").is_err(), "every save is refused");
    assert!(store.record_recent_project("acme", "~/dev/acme").is_ok(), "best effort");
    assert!(std::fs::metadata(&folder).is_err(), "nothing was written");
}

// GSS-FR-OTOZ: each refused save is an ERROR record of its own.
#[test]
fn each_refused_save_is_recorded() {
    let dir = TempDir::new().unwrap();
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"not a folder").unwrap();
    let store = GlobalSettingsStore::with_path(blocker.join("store").join("synthesis.toml"));

    let message = "global settings could not save the store";
    let needle = "the store folder cannot be created";
    let before = errors(message, needle).len();
    assert!(store.save_app_preferences(AppPreferences::default()).is_err());
    assert!(store.save_app_preferences(AppPreferences::default()).is_err());
    assert_eq!(errors(message, needle).len(), before + 2, "one record for each save");
}

// GSS-FR-OTOZ: an in-memory store persists nothing and refuses nothing.
#[test]
fn an_in_memory_store_accepts_every_save() {
    let store = GlobalSettingsStore::in_memory();
    assert!(store.save_app_preferences(AppPreferences::default()).is_ok());
}
