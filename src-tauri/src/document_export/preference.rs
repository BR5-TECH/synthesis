//! The export preference of a project (DXP-FR-YDKJ): the format and the folder
//! of its last export, so the next export starts with them.
//!
//! The record is in the per-project slot of the user-global store
//! (GSS-FR-ERBX), never in the project. These commands always run on the
//! computer of the author (DXP-FR-KQWT), because the destination is there. So
//! the key is the project id of the call and not the open project: the id of a
//! project of a remote environment is its address, and no project is open here.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::State;

use super::convert::Format;
use super::{ERR_INVALID_DESTINATION, ERR_INVALID_FORMAT, ERR_NO_PROJECT_OPEN};
use crate::global_settings::{ExportPreference, GlobalSettingsStore};
use crate::log_fields;
use crate::logging::{self, Domain, LogSink, BUFFER};
use crate::project_scope::ProjectKey;

const ERR_STORE_FAILED: &str = "store_failed";

/// DXP contract surface: what `load_export_preference` returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ExportDefaults {
    pub format: &'static str,
    pub destination: String,
}

/// DXP-FR-LRWR: the stored format, and the stored folder with the base name of
/// `path`. A stored value that is not valid reads as no preference.
pub fn load(
    store: &GlobalSettingsStore,
    key: &str,
    path: &str,
) -> Result<Option<ExportDefaults>, &'static str> {
    if key.is_empty() {
        return Err(ERR_NO_PROJECT_OPEN);
    }
    let stored = store.load_export_preference(key).map_err(|_| ERR_STORE_FAILED)?;
    let Some(ExportPreference { format, folder }) = stored else {
        return Ok(None);
    };
    let (Some(format), Some(stem)) = (Format::parse(&format), Path::new(path).file_stem()) else {
        return Ok(None);
    };
    let folder = PathBuf::from(folder);
    if !folder.is_absolute() {
        return Ok(None);
    }
    let destination = folder.join(format!("{}.{}", stem.to_string_lossy(), format.as_str()));
    Ok(Some(ExportDefaults {
        format: format.as_str(),
        destination: destination.to_string_lossy().into_owned(),
    }))
}

/// DXP-FR-HMSM: store the format and the parent folder of `destination`.
pub fn save(
    store: &GlobalSettingsStore,
    key: &str,
    format: &str,
    destination: &str,
) -> Result<(), &'static str> {
    if key.is_empty() {
        return Err(ERR_NO_PROJECT_OPEN);
    }
    let format = Format::parse(format).ok_or(ERR_INVALID_FORMAT)?;
    let destination = Path::new(destination);
    let folder = destination
        .parent()
        .filter(|_| destination.is_absolute())
        .ok_or(ERR_INVALID_DESTINATION)?;
    let preference = ExportPreference {
        format: format.as_str().to_string(),
        folder: folder.to_string_lossy().into_owned(),
    };
    store.save_export_preference(key, preference).map_err(|_| ERR_STORE_FAILED)
}

/// DXP-FR-BJMV: whether a file is at `destination`.
pub fn check(key: &str, destination: &str) -> Result<bool, &'static str> {
    if key.is_empty() {
        return Err(ERR_NO_PROJECT_OPEN);
    }
    let destination = Path::new(destination);
    if !destination.is_absolute() {
        return Err(ERR_INVALID_DESTINATION);
    }
    Ok(crate::fs::probe_is_file(destination))
}

/// DXP-FR-KQWT: log a failure with its typed error, and with no path.
fn logged<S: LogSink + Clone + Send + 'static, T>(
    sink: &S,
    message: &str,
    outcome: Result<T, &'static str>,
) -> Result<T, String> {
    outcome.map_err(|error| {
        logging::log_warn(
            sink,
            &BUFFER,
            &[Domain::Backend],
            message,
            log_fields! { "error" => error },
        );
        error.to_string()
    })
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_export_preference<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    path: String,
    project: ProjectKey,
    store: State<'_, GlobalSettingsStore>,
) -> Result<Option<ExportDefaults>, String> {
    logged(&app, "export preference not loaded", load(&store, project.as_str(), &path))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn save_export_preference<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    format: String,
    destination: String,
    project: ProjectKey,
    store: State<'_, GlobalSettingsStore>,
) -> Result<(), String> {
    let outcome = save(&store, project.as_str(), &format, &destination);
    logged(&app, "export preference not saved", outcome)
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn check_export_destination<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    destination: String,
    project: ProjectKey,
) -> Result<bool, String> {
    logged(&app, "export destination not checked", check(project.as_str(), &destination))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    // DXP-FR-YDKJ, DXP-FR-HMSM, DXP-FR-LRWR, DXP-FR-KQWT, GSS-FR-ERBX: the
    // preference survives a restart, serves each document of its project with
    // the name of that document, and reaches no other project. A project of a
    // remote environment has its address as its key.
    #[test]
    fn the_last_export_gives_the_defaults_of_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("synthesis.toml");
        let out = dir.path().join("out");
        let remote = "remote://ab12/work/a";
        let store = GlobalSettingsStore::with_path(file.clone());
        assert_eq!(load(&store, "/dev/a", "docs/guide.md"), Ok(None));
        save(&store, "/dev/a", "pdf", &text(&dir.path().join("old/x.pdf"))).unwrap();
        save(&store, "/dev/a", "docx", &text(&out.join("My guide.docx"))).unwrap();
        save(&store, remote, "pdf", &text(&out.join("x.pdf"))).unwrap();

        let store = GlobalSettingsStore::with_path(file);
        for (key, path, format, name) in [
            ("/dev/a", "docs/guide.md", "docx", "guide.docx"),
            ("/dev/a", "other/v1.2 notes.md", "docx", "v1.2 notes.docx"),
            (remote, "docs/guide.md", "pdf", "guide.pdf"),
        ] {
            let expected = ExportDefaults { format, destination: text(&out.join(name)) };
            assert_eq!(load(&store, key, path), Ok(Some(expected)), "{key} {path}");
        }
        assert_eq!(load(&store, "/dev/b", "docs/guide.md"), Ok(None));
    }

    // DXP-FR-HMSM, DXP-FR-LHEV: a refused save keeps the earlier preference.
    #[test]
    fn a_save_that_is_not_valid_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let good = text(&dir.path().join("a.pdf"));
        let root = text(dir.path().ancestors().last().unwrap());
        let store = GlobalSettingsStore::in_memory();
        save(&store, "/p", "pdf", &good).unwrap();
        for (name, key, format, destination, error) in [
            ("format", "/p", "odt", good.as_str(), ERR_INVALID_FORMAT),
            ("relative", "/p", "docx", "out/a.docx", ERR_INVALID_DESTINATION),
            ("no parent", "/p", "docx", root.as_str(), ERR_INVALID_DESTINATION),
            ("no project", "", "docx", good.as_str(), ERR_NO_PROJECT_OPEN),
        ] {
            assert_eq!(save(&store, key, format, destination), Err(error), "{name}");
        }
        assert_eq!(load(&store, "/p", "a.md").unwrap().unwrap().destination, good);
        assert_eq!(load(&store, "", "a.md"), Err(ERR_NO_PROJECT_OPEN));
    }

    // DXP-FR-HMSM, DXP-FR-KQWT: a store that does not write keeps what it had,
    // and the failure is one WARN record with its typed error and no path.
    #[test]
    fn a_store_that_does_not_write_keeps_the_preference_and_logs_no_path() {
        let dir = tempfile::tempdir().unwrap();
        // A file stands where the folder of the store must be.
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let store = GlobalSettingsStore::with_path(blocker.join("store/synthesis.toml"));
        let message = "the save of this test failed";
        let destination = text(&dir.path().join("secret-name.pdf"));
        let outcome = save(&store, "/p", "pdf", &destination);
        assert_eq!(
            logged(&logging::Unpublished, message, outcome),
            Err(ERR_STORE_FAILED.to_string())
        );
        assert_eq!(load(&store, "/p", "a.md"), Ok(None));

        let page = BUFFER.query(&logging::LogFilter::default(), None, 20_000).unwrap();
        let records: Vec<_> = page.records.iter().filter(|r| r.message == message).collect();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].level, logging::LogLevel::Warn);
        let fields = serde_json::to_value(&records[0].fields).unwrap();
        assert_eq!(fields, serde_json::json!({ "error": ERR_STORE_FAILED }));
    }

    // DXP-FR-LRWR: a damaged record reads as no preference.
    #[test]
    fn a_stored_value_that_is_not_valid_is_no_preference() {
        let store = GlobalSettingsStore::in_memory();
        let folder = text(tempfile::tempdir().unwrap().path());
        for (format, folder) in [("odt", folder.as_str()), ("pdf", "out"), ("", "")] {
            let record = ExportPreference { format: format.into(), folder: folder.into() };
            store.save_export_preference("/p", record).unwrap();
            assert_eq!(load(&store, "/p", "a.md"), Ok(None), "{format} {folder}");
        }
    }

    // DXP-FR-BJMV: only a file counts, and a relative path is refused.
    #[test]
    fn the_check_finds_a_file_at_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.pdf");
        assert_eq!(check("/p", &text(&file)), Ok(false));
        std::fs::write(&file, "x").unwrap();
        assert_eq!(check("/p", &text(&file)), Ok(true));
        assert_eq!(check("/p", &text(dir.path())), Ok(false));
        assert_eq!(check("/p", "a.pdf"), Err(ERR_INVALID_DESTINATION));
        assert_eq!(check("", &text(&file)), Err(ERR_NO_PROJECT_OPEN));
    }
}
