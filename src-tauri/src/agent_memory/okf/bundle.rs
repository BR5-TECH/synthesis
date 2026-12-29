//! A bundle: a `.zip` file or a folder of concepts (OKF-FR-VLFU to OKF-FR-TJQB, OKF-FR-DDDR
//! to OKF-FR-JGGJ).

use std::io::{Cursor, Read, Write as _};
use std::path::{Component, Path};

use sha2::{Digest, Sha256};
use yaml_serde::{Mapping, Value};
use zip::write::SimpleFileOptions;

use super::reading::{self, Concept, File};
use super::{document, BundleError};
use crate::agent_memory::model::MemoryEntry;
use crate::document_export::convert::frontmatter;
use crate::fs::{EntryKind, FsAccess};

/// OKF-FR-JGGJ.
const MAX_CONCEPTS: usize = 1_000;
const MAX_UNPACKED: u64 = 32 * 1024 * 1024;
const MAX_FILE: u64 = 256 * 1024;
const MAX_FRONTMATTER: usize = 16 * 1024;
/// How many names a bundle can hold in all, so that a large folder that somebody selected
/// by mistake ends the walk.
const MAX_NAMES: usize = 20_000;

/// The files of a bundle, before anybody reads them as concepts.
type Files = Vec<(String, Content)>;

enum Content {
    Text(String),
    /// Why the file can not be read.
    Refused(&'static str),
}

/// What a bundle holds.
#[derive(Debug)]
pub struct Bundle {
    pub title: Option<String>,
    pub version: Option<String>,
    /// OKF-FR-FKNG: another content gives another digest.
    pub digest: String,
    pub concepts: Vec<Concept>,
}

/// OKF-FR-VLFU: the bundle of `entries` as the bytes of a `.zip` file.
pub fn write_bundle(
    title: &str,
    about: &str,
    entries: &[MemoryEntry],
) -> Result<Vec<u8>, BundleError> {
    let paths = document::paths_of(entries);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let index = document::index(title, about, entries, &paths);
    let mut files = vec![("index.md".to_string(), index)];
    files.extend(entries.iter().map(|e| (paths[&e.id].clone(), document::write(e, &paths))));
    for (path, text) in files {
        zip.start_file(path, SimpleFileOptions::default()).map_err(|_| BundleError::WriteFailed)?;
        zip.write_all(text.as_bytes()).map_err(|_| BundleError::WriteFailed)?;
    }
    zip.finish().map(Cursor::into_inner).map_err(|_| BundleError::WriteFailed)
}

/// OKF-FR-ETIW: whether a file can be a concept or the index of the root.
fn is_wanted(path: &str) -> bool {
    path.ends_with(".md") && !path.split('/').any(|part| part.starts_with('.'))
}

fn content_of(bytes: Vec<u8>) -> Content {
    match String::from_utf8(bytes) {
        Ok(text) => Content::Text(text),
        Err(_) => Content::Refused("unreadable"),
    }
}

/// OKF-FR-PLNK: the path of an entry of an archive, with `/` between its parts.
fn safe_path(name: &str) -> Result<String, BundleError> {
    let name = name.replace('\\', "/");
    let path = Path::new(&name);
    let is_safe =
        path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    // A drive of Windows is no component on another system.
    match is_safe && !name.contains(':') && !name.contains('\0') {
        true => Ok(name.trim_start_matches("./").to_string()),
        false => Err(BundleError::Unsafe),
    }
}

/// OKF-FR-PLNK, OKF-FR-JGGJ: the count is of what comes out, and not of what the archive
/// says about itself.
fn from_zip(bytes: Vec<u8>) -> Result<Files, BundleError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| BundleError::Unreadable)?;
    if archive.len() > MAX_NAMES {
        return Err(BundleError::TooLarge);
    }
    let mut files = Files::new();
    let mut left = MAX_UNPACKED;
    for at in 0..archive.len() {
        let mut entry = archive.by_index(at).map_err(|_| BundleError::Unreadable)?;
        let path = safe_path(&entry.name().map_err(|_| BundleError::Unreadable)?)?;
        // A folder ends with `/`, so it is no wanted file. The content of a link is a path.
        let is_link = entry.unix_mode().is_some_and(|mode| mode & 0o170_000 == 0o120_000);
        if is_link || !is_wanted(&path) {
            continue;
        }
        let mut bytes = Vec::new();
        let most = left.min(MAX_FILE) + 1;
        let read = entry.by_ref().take(most).read_to_end(&mut bytes);
        let size = bytes.len() as u64;
        if size > left {
            return Err(BundleError::TooLarge);
        }
        left -= size;
        let content = match read {
            Err(_) => Content::Refused("unreadable"),
            Ok(_) if size > MAX_FILE => Content::Refused("too_large"),
            Ok(_) => content_of(bytes),
        };
        files.push((path, content));
    }
    Ok(files)
}

/// OKF-FR-PLNK: the instance reaches this folder alone, and no link is followed.
fn from_folder(folder: &Path) -> Result<Files, BundleError> {
    let access = FsAccess::builder()
        .read_only_folder(folder)
        .build()
        .map_err(|_| BundleError::Unreadable)?;
    let mut files = Files::new();
    let mut left = MAX_UNPACKED;
    let mut names = 0;
    let mut folders = vec![String::new()];
    while let Some(place) = folders.pop() {
        let inside = access.list_dir(folder.join(&place)).map_err(|_| BundleError::Unreadable)?;
        for entry in inside {
            names += 1;
            if names > MAX_NAMES {
                return Err(BundleError::TooLarge);
            }
            let path = match place.is_empty() {
                true => entry.name.clone(),
                false => format!("{place}/{}", entry.name),
            };
            match entry.kind {
                EntryKind::Dir if !entry.name.starts_with('.') => folders.push(path),
                EntryKind::File if is_wanted(&path) => {
                    let full = folder.join(&path);
                    let size = access.file_info(&full).map_or(0, |info| info.size);
                    let content = match size > MAX_FILE {
                        true => Content::Refused("too_large"),
                        false => match access.read_regular_bytes(&full, MAX_FILE) {
                            Ok(bytes) if bytes.len() as u64 > left => {
                                return Err(BundleError::TooLarge)
                            }
                            Ok(bytes) => {
                                left -= bytes.len() as u64;
                                content_of(bytes)
                            }
                            Err(_) => Content::Refused("unreadable"),
                        },
                    };
                    files.push((path, content));
                }
                _ => {}
            }
        }
    }
    Ok(files)
}

/// OKF-FR-DDDR: an archive usually holds one folder with the bundle in it.
fn at_root(files: Files) -> Files {
    let top = |path: &str| path.split_once('/').map(|(top, _)| top.to_string());
    let Some(Some(first)) = files.first().map(|(path, _)| top(path)) else { return files };
    if !files.iter().all(|(path, _)| top(path).as_deref() == Some(&first)) {
        return files;
    }
    let inner = first.len() + 1;
    files.into_iter().map(|(path, content)| (path[inner..].to_string(), content)).collect()
}

fn digest_of(files: &Files) -> String {
    let mut hasher = Sha256::new();
    for (path, content) in files {
        let text = match content {
            Content::Text(text) => text.as_str(),
            Content::Refused(why) => why,
        };
        for part in [path.as_str(), text] {
            hasher.update((part.len() as u64).to_le_bytes());
            hasher.update(part.as_bytes());
        }
    }
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// OKF-FR-DDDR to OKF-FR-JGGJ: the bundle at `path`. `now` is the present instant.
pub fn read_bundle(path: &Path, now: &str) -> Result<Bundle, BundleError> {
    // A dialog gives an absolute path, so another one did not come from the author.
    if !path.is_absolute() {
        return Err(BundleError::Unreadable);
    }
    let is_folder = FsAccess::builder().read_only_folder(path).build().is_ok();
    let mut files = match is_folder {
        true => from_folder(path)?,
        false => {
            let access = FsAccess::builder()
                .read_only_file(path)
                .build()
                .map_err(|_| BundleError::Unreadable)?;
            // An archive of this limit can not be smaller than what it holds by much.
            let size = access.file_info(path).map_err(|_| BundleError::Unreadable)?.size;
            if size > MAX_UNPACKED {
                return Err(BundleError::TooLarge);
            }
            let bytes = access
                .read_regular_bytes(path, MAX_UNPACKED)
                .map_err(|_| BundleError::Unreadable)?;
            from_zip(bytes)?
        }
    };
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut files = at_root(files);
    // An archive can hold one name two times. A path names one concept.
    files.dedup_by(|later, first| later.0 == first.0);
    let digest = digest_of(&files);
    let mut bundle = Bundle { title: None, version: None, digest, concepts: Vec::new() };
    for (path, content) in files {
        if bundle.concepts.len() > MAX_CONCEPTS {
            return Err(BundleError::TooLarge);
        }
        let name = path.rsplit('/').next().unwrap_or(&path);
        let text = match (name, content) {
            ("index.md", Content::Text(text)) if path == "index.md" => {
                let block = frontmatter::split(&text).frontmatter.unwrap_or_default();
                let map: Mapping = yaml_serde::from_str(block).unwrap_or_default();
                let said = |key: &str| match map.get(key) {
                    Some(Value::String(text)) => Some(text.chars().take(200).collect()),
                    Some(Value::Number(number)) => Some(number.to_string()),
                    _ => None,
                };
                (bundle.title, bundle.version) = (said("title"), said("okf_version"));
                continue;
            }
            ("index.md" | "log.md", _) => continue,
            (_, Content::Refused(why)) => {
                bundle.concepts.push(reading::refused(&path, why));
                continue;
            }
            (_, Content::Text(text)) => text,
        };
        let block = frontmatter::split(&text).frontmatter;
        if block.is_some_and(|block| block.len() > MAX_FRONTMATTER) {
            bundle.concepts.push(reading::refused(&path, "too_large"));
        } else if let File::Concept(concept) = reading::read(&path, &text, now) {
            bundle.concepts.push(*concept);
        }
    }
    match bundle.concepts.len() {
        0 => Err(BundleError::Empty),
        count if count > MAX_CONCEPTS => Err(BundleError::TooLarge),
        _ => Ok(bundle),
    }
}
