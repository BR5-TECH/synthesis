//! The image of a paste into a host terminal (TRS-FR-ZDUI, TRS-FR-QTAW).
//!
//! A terminal can carry text alone. An image on the clipboard goes to a file
//! in the system temporary folder, and the terminal pastes the path of that
//! file. Claude Code attaches an image when a path to an image file is pasted.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::model::TerminalError;
use crate::fs::{EntryKind, FsAccess};

/// TRS-FR-ZDUI: the folder of the paste files, in the system temporary folder.
pub const PASTE_FOLDER: &str = "synthesis-paste";
/// TRS-FR-ZDUI: the largest image that a paste saves.
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
/// TRS-FR-ZDUI: a paste file older than this is removed by the next save.
pub const MAX_FILE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// TRS-FR-ZDUI: the file extension of each accepted image type.
pub fn extension_of(mime: &str) -> Option<&'static str> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        _ => None,
    }
}

/// A file name that no other paste of this process or another process has.
fn new_file_name(extension: &str, now: SystemTime) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = now.duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("paste-{nanos:x}-{:x}-{count:x}.{extension}", std::process::id())
}

/// TRS-FR-ZDUI: removes the files of `folder` that are older than
/// `MAX_FILE_AGE` at `now`. Returns how many it removed. A file it cannot read
/// or remove stays.
fn prune(access: &FsAccess, folder: &Path, now: SystemTime) -> usize {
    let Ok(entries) = access.list_dir(folder) else { return 0 };
    let mut removed = 0;
    for entry in entries.into_iter().filter(|e| e.kind == EntryKind::File) {
        let path = folder.join(&entry.name);
        let old = access
            .file_info(&path)
            .ok()
            .and_then(|info| info.modified)
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > MAX_FILE_AGE);
        if old && access.delete_path(&path, false).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The outcome of a save, for the log record of the caller.
#[derive(Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub pruned: usize,
}

/// TRS-FR-ZDUI, TRS-FR-QTAW: checks the type and the size, removes the old
/// files, and writes `bytes` to a new file in `temp_root/synthesis-paste`.
pub fn save_image(
    temp_root: &Path,
    mime: &str,
    bytes: &[u8],
    now: SystemTime,
) -> Result<Saved, TerminalError> {
    let extension =
        extension_of(mime).ok_or_else(|| TerminalError::new("unsupported_image_type"))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(TerminalError::new("input_too_large"));
    }
    let write_failed =
        |e: crate::fs::FsError| TerminalError::with_message("write_failed", e.to_string());
    let access = FsAccess::builder()
        .allow_root(temp_root)
        .build()
        .map_err(|e| TerminalError::with_message("write_failed", e.to_string()))?;
    let folder = access
        .roots()
        .first()
        .cloned()
        .unwrap_or_else(|| temp_root.to_path_buf())
        .join(PASTE_FOLDER);
    match access.create_dir(&folder) {
        Ok(()) | Err(crate::fs::FsError::AlreadyExists { .. }) => {}
        Err(e) => return Err(write_failed(e)),
    }
    let pruned = prune(&access, &folder, now);
    let path = folder.join(new_file_name(extension, now));
    access.write_bytes_atomic(&path, bytes).map_err(write_failed)?;
    Ok(Saved { path, pruned })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tempfile::TempDir {
        tempfile::tempdir().expect("temp dir")
    }

    // TRS-FR-ZDUI: an image goes to a new file in the paste folder, and the
    // path is absolute.
    #[test]
    fn saves_the_image_in_the_paste_folder() {
        let dir = root();
        let saved =
            save_image(dir.path(), "image/png", b"\x89PNG data", SystemTime::now()).unwrap();
        assert!(saved.path.is_absolute());
        assert_eq!(saved.path.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(
            saved.path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()),
            Some(PASTE_FOLDER)
        );
        assert_eq!(std::fs::read(&saved.path).unwrap(), b"\x89PNG data");
    }

    // TRS-FR-ZDUI: two pastes of one moment get two files.
    #[test]
    fn each_paste_gets_its_own_file() {
        let dir = root();
        let now = SystemTime::now();
        let a = save_image(dir.path(), "image/jpeg", b"a", now).unwrap();
        let b = save_image(dir.path(), "image/jpeg", b"b", now).unwrap();
        assert_ne!(a.path, b.path);
        assert_eq!(a.path.extension().and_then(|e| e.to_str()), Some("jpg"));
    }

    // TRS-FR-ZDUI: the four types are accepted, in any case.
    #[test]
    fn accepts_the_four_image_types() {
        assert_eq!(extension_of("image/png"), Some("png"));
        assert_eq!(extension_of("IMAGE/JPEG"), Some("jpg"));
        assert_eq!(extension_of("image/gif"), Some("gif"));
        assert_eq!(extension_of("image/webp"), Some("webp"));
    }

    // TRS-FR-QTAW: another type is refused and writes nothing.
    #[test]
    fn refuses_another_type() {
        let dir = root();
        let err =
            save_image(dir.path(), "image/svg+xml", b"<svg/>", SystemTime::now()).unwrap_err();
        assert_eq!(err.code, "unsupported_image_type");
        assert!(!dir.path().join(PASTE_FOLDER).exists());
    }

    // TRS-FR-ZDUI, TRS-FR-QTAW: 20 MiB is accepted, and one byte more is refused.
    #[test]
    fn refuses_more_than_twenty_mebibytes() {
        let dir = root();
        let limit = vec![0u8; MAX_IMAGE_BYTES];
        assert!(save_image(dir.path(), "image/png", &limit, SystemTime::now()).is_ok());
        let over = vec![0u8; MAX_IMAGE_BYTES + 1];
        let err = save_image(dir.path(), "image/png", &over, SystemTime::now()).unwrap_err();
        assert_eq!(err.code, "input_too_large");
    }

    // TRS-FR-ZDUI: a save removes the paste files older than 24 hours, and
    // keeps the newer ones.
    #[test]
    fn a_save_removes_files_older_than_a_day() {
        let dir = root();
        let first = save_image(dir.path(), "image/png", b"old", SystemTime::now()).unwrap();
        let second = save_image(dir.path(), "image/png", b"new", SystemTime::now()).unwrap();
        // A day and a minute later, both files are old.
        let later = SystemTime::now() + MAX_FILE_AGE + Duration::from_secs(60);
        let third = save_image(dir.path(), "image/png", b"third", later).unwrap();
        assert_eq!(third.pruned, 2);
        assert!(!first.path.exists());
        assert!(!second.path.exists());
        assert!(third.path.exists());
        // An hour later, nothing is old.
        let soon = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(save_image(dir.path(), "image/png", b"x", soon).unwrap().pruned, 0);
        assert!(third.path.exists());
    }

    // TRS-FR-QTAW: a paste folder that cannot be made is `write_failed`.
    #[test]
    fn a_failed_write_is_write_failed() {
        let dir = root();
        std::fs::write(dir.path().join(PASTE_FOLDER), b"a file, not a folder").unwrap();
        let err = save_image(dir.path(), "image/png", b"x", SystemTime::now()).unwrap_err();
        assert_eq!(err.code, "write_failed");
    }
}
