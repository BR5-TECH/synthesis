//! The folders of a run that the exchange does not carry, as `tar` archives
//! over SSH (REX-FR-SIDE).

use std::path::{Component, Path};
use std::sync::Arc;

use crate::compute::{ComputeError, ERR_REMOTE_COMMAND};
use crate::fs::{EntryKind, FsAccess};

/// The largest total size of the files of one archive.
pub(super) const LIMIT: usize = 64 * 1024 * 1024;

fn failed(_: impl std::fmt::Display) -> ComputeError {
    ComputeError::new(ERR_REMOTE_COMMAND, "A folder of the run could not be copied.")
}

fn access(directory: &Path) -> Result<Arc<FsAccess>, ComputeError> {
    FsAccess::builder().allow_root(directory).build().map(Arc::new).map_err(failed)
}

fn append(
    archive: &mut tar::Builder<Vec<u8>>,
    name: &str,
    bytes: &[u8],
) -> Result<(), ComputeError> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    archive.append_data(&mut header, name, bytes).map_err(failed)
}

/// The files of `folders` below `directory`, and their names. A folder that is
/// not there, and a link, add nothing.
pub fn pack(directory: &Path, folders: &[String]) -> Result<(Vec<u8>, Vec<String>), ComputeError> {
    let fs = access(directory)?;
    let mut archive = tar::Builder::new(Vec::new());
    let mut size = 0;
    let mut names = Vec::new();
    let mut waiting: Vec<String> = folders.to_vec();
    while let Some(folder) = waiting.pop() {
        let Ok(entries) = fs.list_dir(directory.join(&folder)) else { continue };
        for entry in entries {
            let name = format!("{folder}/{}", entry.name);
            match entry.kind {
                EntryKind::Dir => waiting.push(name),
                EntryKind::File => {
                    let bytes = fs.read_bytes(directory.join(&name)).map_err(failed)?;
                    size += bytes.len();
                    if size > LIMIT {
                        return Err(failed("too large"));
                    }
                    append(&mut archive, &name, &bytes)?;
                    names.push(name);
                }
                _ => {}
            }
        }
    }
    Ok((archive.into_inner().map_err(failed)?, names))
}

/// An archive of files that are held in memory.
pub fn pack_files<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Vec<u8>, ComputeError> {
    let mut archive = tar::Builder::new(Vec::new());
    for (name, bytes) in files {
        append(&mut archive, name, bytes)?;
    }
    archive.into_inner().map_err(failed)
}

/// The largest archive: the files and their headers.
pub(super) const ARCHIVE_LIMIT: usize = LIMIT + 16 * 1024 * 1024;

/// Write what the archive of the machine holds of `folders`, and remove each of
/// the `sent` files that it does not hold. An entry outside those folders, or
/// one that is no plain file, is left out.
pub fn unpack(
    directory: &Path,
    folders: &[String],
    sent: &[String],
    bytes: &[u8],
) -> Result<(), ComputeError> {
    let fs = access(directory)?;
    if bytes.len() > ARCHIVE_LIMIT {
        return Err(failed("too large"));
    }
    let inside = |path: &Path| {
        path.components().all(|c| matches!(c, Component::Normal(_)))
            && folders.iter().any(|folder| path.starts_with(folder))
    };
    let mut files = Vec::new();
    let mut archive = tar::Archive::new(bytes);
    // No folder is left on the machine where the archive is empty.
    let entries = (!bytes.is_empty()).then(|| archive.entries().map_err(failed)).transpose()?;
    for entry in entries.into_iter().flatten() {
        let mut entry = entry.map_err(failed)?;
        if entry.header().entry_type() != tar::EntryType::Regular {
            continue;
        }
        let path = entry.path().map_err(failed)?.into_owned();
        if !inside(&path) {
            continue;
        }
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut content).map_err(failed)?;
        files.push((path, content));
    }
    for name in sent.iter().filter(|name| inside(Path::new(name))) {
        let gone = !files.iter().any(|(path, _)| path.as_path() == Path::new(name));
        let target = directory.join(name);
        if gone && fs.file_info(&target).is_ok() {
            fs.delete_path(&target, false).map_err(failed)?;
        }
    }
    for (path, content) in files {
        let target = directory.join(path);
        fs.write_bytes_atomic(&target, &content).map_err(failed)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // REX-FR-SIDE: a file that went to the machine and is not there after the
    // turn is removed here too, and no other file is.
    #[test]
    fn a_file_that_the_machine_removed_is_removed_here() {
        for kept in [vec!["notes/a.md"], vec![]] {
            let directory = tempfile::tempdir().unwrap();
            let fs = access(directory.path()).unwrap();
            fs.create_dir(directory.path().join("notes")).unwrap();
            for name in ["notes/a.md", "notes/b.md", "own.md"] {
                fs.write_bytes_atomic(directory.path().join(name), b"x").unwrap();
            }
            let folders = ["notes".to_string()];
            let (_, mut sent) = pack(directory.path(), &folders).unwrap();
            sent.push("own.md".to_string());
            // An archive of no file is empty: the machine holds no folder. The
            // machine cannot write outside the folders of the run.
            let outside = ["own.md", ".git/config"];
            let archive = match kept.is_empty() {
                true => Vec::new(),
                false => {
                    let names = kept.iter().chain(&outside);
                    pack_files(names.map(|name| (*name, b"y".as_slice()))).unwrap()
                }
            };

            unpack(directory.path(), &folders, &sent, &archive).unwrap();

            for name in ["notes/a.md", "notes/b.md"] {
                let held = fs.file_info(directory.path().join(name)).is_ok();
                assert_eq!(held, kept.contains(&name), "{kept:?}: {name}");
            }
            let own = fs.read_bytes(directory.path().join("own.md")).unwrap();
            assert_eq!(own, b"x", "{kept:?}");
            assert!(fs.file_info(directory.path().join(".git/config")).is_err(), "{kept:?}");
        }
    }
}
