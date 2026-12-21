//! The build folders of a project (PSS-FR-FYLN, PSS-FR-NJSG).
//!
//! Project-public: which folders hold build output or installed dependencies is
//! a property of the project's build. The author edits the array in
//! `project.toml`, and a launch reads it through the one function here.

use super::public_store::load_public;
use crate::log_fields;
use crate::logging::{self, Domain, BUFFER};

/// The key in `project.toml` (PSS-FR-FYLN).
pub const KEY: &str = "buildFolders";

/// PSS-FR-NJSG: the most folders one project has.
pub const MAX_FOLDERS: usize = 16;

/// PSS-FR-NJSG: the normalised folder of one stored entry, or why it is dropped.
fn folder_of(entry: &toml::Value) -> Result<String, &'static str> {
    let text = entry.as_str().ok_or("not_text")?;
    if text.starts_with('/') {
        return Err("absolute");
    }
    let folder = text.trim_end_matches('/');
    if folder.is_empty() {
        return Err("empty");
    }
    if folder.contains([',', '\\', '\n', '\r']) {
        return Err("character");
    }
    let mut segments = folder.split('/');
    if segments.clone().any(|segment| matches!(segment, "" | "." | "..")) {
        return Err("segment");
    }
    if matches!(segments.next(), Some(".git" | ".synthesis")) {
        return Err("reserved");
    }
    Ok(folder.to_string())
}

/// Whether `folder` equals `other` or lies in it.
pub(crate) fn lies_in(folder: &str, other: &str) -> bool {
    folder.strip_prefix(other).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// PSS-FR-NJSG: the valid entries, in their stored order, and the reason of
/// each entry that is dropped.
fn valid_folders(entries: &[toml::Value]) -> (Vec<String>, Vec<&'static str>) {
    let mut folders: Vec<String> = Vec::new();
    let mut dropped = Vec::new();
    for entry in entries {
        match folder_of(entry) {
            Ok(folder)
                if folders.iter().any(|held| lies_in(&folder, held) || lies_in(held, &folder)) =>
            {
                dropped.push("overlaps_earlier_entry");
            }
            Ok(_) if folders.len() == MAX_FOLDERS => dropped.push("too_many"),
            Ok(folder) => folders.push(folder),
            Err(reason) => dropped.push(reason),
        }
    }
    (folders, dropped)
}

/// PSS-FR-FYLN: the build folders of the project at `root`. A store that cannot
/// be read gives none, and its own record says why (PSS-FR-10).
pub fn read_build_folders(root: &crate::fs::RootFs) -> Vec<String> {
    let Ok(table) = load_public(root) else {
        return Vec::new();
    };
    let Some(value) = table.get(KEY) else {
        return Vec::new();
    };
    let (folders, dropped) = match value.as_array() {
        Some(entries) => valid_folders(entries),
        None => (Vec::new(), vec!["not_a_list"]),
    };
    if !dropped.is_empty() {
        logging::log_warn(
            &logging::Unpublished,
            &BUFFER,
            &[Domain::Backend],
            "project settings dropped build folder entries that are not valid",
            log_fields! { "dropped" => dropped.len(), "reasons" => dropped.join(",") },
        );
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::fs::RootFs::for_root(dir.path());
        root.write_text_atomic(dir.path().join(".synthesis/project.toml"), text).unwrap();
        read_build_folders(&root)
    }

    // PSS-FR-FYLN: an absent key and an absent file are an empty list, and the
    // stored order stays.
    #[test]
    fn the_stored_folders_are_read_in_order() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_build_folders(&crate::fs::RootFs::for_root(dir.path())).is_empty());
        assert!(read("lineEndings = \"lf\"\n").is_empty());
        assert_eq!(
            read("buildFolders = [\"node_modules\", \"src-tauri/target/\"]\n"),
            ["node_modules", "src-tauri/target"]
        );
    }

    // PSS-FR-NJSG: each entry that is not valid is dropped alone.
    #[test]
    fn an_entry_that_is_not_valid_is_dropped_alone() {
        for bad in [
            "1",
            "\"\"",
            "\"/\"",
            "\"/tmp/x\"",
            "\"..\"",
            "\"a/../b\"",
            "\"./a\"",
            "\"a//b\"",
            "\"a,b\"",
            "\"a\\\\b\"",
            "\"a\\nb\"",
            "\".git\"",
            "\".git/objects\"",
            "\".synthesis/x\"",
            "\"target\"",
            "\"target/debug\"",
            "\"target/\"",
            "\"a\\rb\"",
            "\"a/..\"",
            "\"a/.\"",
            "\".synthesis\"",
        ] {
            let text = format!("buildFolders = [\"target\", {bad}, \"dist\"]\n");
            assert_eq!(read(&text), ["target", "dist"], "{bad}");
        }
        // A name that only starts like a held folder or a reserved name stays.
        assert_eq!(
            read("buildFolders = [\"target\", \"target-lint\", \".github-cache\"]\n"),
            ["target", "target-lint", ".github-cache"]
        );
    }

    // PSS-FR-NJSG: a folder that holds an earlier entry is dropped too, so no
    // volume stands in another. The record names each reason.
    #[test]
    fn a_folder_that_holds_an_earlier_entry_is_dropped() {
        assert_eq!(read("buildFolders = [\"a/b\", \"a\", \"c\"]\n"), ["a/b", "c"]);
        let (_, dropped) = valid_folders(&["a/b", "a", "/x"].map(toml::Value::from));
        assert_eq!(dropped, ["overlaps_earlier_entry", "absolute"]);
        let records = BUFFER.query(&logging::LogFilter::default(), None, 20_000).unwrap().records;
        assert!(records.iter().any(|r| r.level == logging::LogLevel::Warn
            && r.message == "project settings dropped build folder entries that are not valid"
            && r.fields.get("reasons").and_then(|v| v.as_str()) == Some("overlaps_earlier_entry")));
    }

    // PSS-FR-NJSG: the first 16 valid entries stay. A value of another type and
    // a damaged file give an empty list.
    #[test]
    fn the_list_is_bounded_and_a_damaged_store_gives_none() {
        // An entry that is not valid takes none of the 16 places.
        let mut many = vec!["\"/bad\"".to_string()];
        many.extend((0..20).map(|n| format!("\"f{n}\"")));
        let folders = read(&format!("buildFolders = [{}]\n", many.join(",")));
        assert_eq!(folders.len(), MAX_FOLDERS);
        assert_eq!(folders.last().map(String::as_str), Some("f15"));
        assert!(read("buildFolders = \"target\"\n").is_empty());
        assert!(read("buildFolders = [\n").is_empty());
    }

    // PSS-FR-NJSG, PSS-FR-17: a write of another section keeps the array.
    #[test]
    fn a_write_of_another_section_keeps_the_array() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::fs::RootFs::for_root(dir.path());
        let path = dir.path().join(".synthesis/project.toml");
        root.write_text_atomic(&path, "buildFolders = [\"target\"]\n").unwrap();
        super::super::public_store::save_project_config_to(&root, Default::default()).unwrap();
        assert_eq!(read_build_folders(&root), ["target"]);
    }
}
