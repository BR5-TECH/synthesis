//! Where the image references of one document resolve, and the read of the file
//! that one names (DIM-FR-HAYG to DIM-FR-LDTL).

use std::path::{Path, PathBuf};

use crate::fs::{EntryKind, FsAccess, FsError};

/// DIM-FR-RCDQ: why an image is not visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unseen {
    Web,
    Outside,
    Missing,
    TooLarge,
    Unsupported,
}

impl Unseen {
    /// The reason as an agent reads it.
    pub fn reason(self) -> &'static str {
        match self {
            Unseen::Web => "web address, not loaded",
            Unseen::Outside => "outside the project",
            Unseen::Missing => "no such file",
            Unseen::TooLarge => "too large",
            Unseen::Unsupported => "not a supported image type",
        }
    }

    /// The code of `read_document_image`.
    pub fn code(self) -> &'static str {
        match self {
            Unseen::Web | Unseen::Outside => "image_outside_project",
            Unseen::Missing => "image_not_found",
            Unseen::TooLarge => "image_too_large",
            Unseen::Unsupported => "image_not_supported",
        }
    }
}

/// DIM-FR-VXBP: the bound of a comment attachment (CMS-FR-47).
pub const MAX_IMAGE_BYTES: u64 = crate::task_assets::MAX_IMAGE_BYTES as u64;

/// The first bytes of a file that tell its type.
const HEAD_BYTES: u64 = 64;

/// An image file that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageFile {
    pub media_type: &'static str,
    pub bytes: Vec<u8>,
}

/// The folder of a document in the root that its references can not leave.
pub struct Place<'a> {
    access: &'a FsAccess,
    root: PathBuf,
    /// The folder of the document, relative to the root, with `/`.
    folder: String,
    /// VIM-FR-HVMI: the assets of a task are the only files that its prompt
    /// can show.
    task_assets: Option<PathBuf>,
}

impl<'a> Place<'a> {
    /// The place of the document at `document`, a path relative to `root`.
    /// `None` is the root itself (DIM-FR-IIQW).
    pub fn of(access: &'a FsAccess, root: &Path, document: Option<&str>) -> Self {
        let document = document.unwrap_or_default().replace('\\', "/");
        let folder = document.rsplit_once('/').map(|(folder, _)| folder).unwrap_or_default();
        Place { access, root: root.to_path_buf(), folder: folder.to_string(), task_assets: None }
    }

    /// The place of the prompt of a task, whose images are in `assets`.
    pub fn of_task(access: &'a FsAccess, assets: PathBuf) -> Self {
        Place { access, root: PathBuf::new(), folder: String::new(), task_assets: Some(assets) }
    }

    /// DIM-FR-HAYG, DIM-FR-VMHD: the file that a destination names.
    fn path_of(&self, destination: &str) -> Result<PathBuf, Unseen> {
        let destination = destination.trim();
        if let Some(assets) = &self.task_assets {
            return match crate::task_assets::resolve_destination(destination) {
                crate::task_assets::Destination::Asset(name) => Ok(assets.join(name)),
                _ if is_web(destination) => Err(Unseen::Web),
                _ => Err(Unseen::Outside),
            };
        }
        if is_web(destination) {
            return Err(Unseen::Web);
        }
        let path = destination.split(['#', '?']).next().unwrap_or_default().replace('\\', "/");
        // A `:` in the first segment is a scheme, or the drive of an absolute path.
        let scheme = path.split('/').next().is_some_and(|first| first.contains(':'));
        if path.is_empty() || path.starts_with('/') || scheme {
            return Err(Unseen::Outside);
        }
        // A Markdown renderer writes a `\\` as `%5C`.
        let path = crate::task_assets::percent_decode(&path).replace('\\', "/");
        let relative = format!("{}/{path}", self.folder);
        crate::fs::resolve_under(&self.root, relative.trim_start_matches('/'))
            .map_err(|_| Unseen::Outside)
    }

    /// The path, the size, and the type of the image file, from its first bytes.
    fn probe(&self, destination: &str) -> Result<(PathBuf, u64, &'static str), Unseen> {
        let path = self.path_of(destination)?;
        let info = self.access.file_info(&path).map_err(unseen)?;
        if info.kind != EntryKind::File {
            return Err(Unseen::Missing);
        }
        if info.size > MAX_IMAGE_BYTES {
            return Err(Unseen::TooLarge);
        }
        let head = self.access.read_range(&path, 0, info.size.min(HEAD_BYTES)).map_err(unseen)?;
        let media_type =
            crate::task_assets::raster_type_of_bytes(&head).ok_or(Unseen::Unsupported)?;
        Ok((path, info.size, media_type))
    }

    /// The type and the size of the image that `destination` names.
    pub fn look(&self, destination: &str) -> Result<(&'static str, u64), Unseen> {
        self.probe(destination).map(|(_, size, media_type)| (media_type, size))
    }

    /// DIM-FR-VXBP, DIM-FR-LDTL: the image that `destination` names.
    pub fn read(&self, destination: &str) -> Result<ImageFile, Unseen> {
        let (path, _, _) = self.probe(destination)?;
        let bytes = self.access.read_regular_bytes(&path, MAX_IMAGE_BYTES).map_err(unseen)?;
        // The type is the one of the bytes that go out, and not of an earlier read.
        let media_type =
            crate::task_assets::raster_type_of_bytes(&bytes).ok_or(Unseen::Unsupported)?;
        Ok(ImageFile { media_type, bytes })
    }
}

/// Whether a destination is an address of another host.
fn is_web(destination: &str) -> bool {
    let lower = destination.to_ascii_lowercase();
    lower.starts_with("//") || lower.starts_with("http:") || lower.starts_with("https:")
}

fn unseen(error: FsError) -> Unseen {
    match error {
        FsError::TooLarge { .. } => Unseen::TooLarge,
        FsError::EscapesAllowedRoots { .. }
        | FsError::PathEscape { .. }
        | FsError::RelativePath { .. } => Unseen::Outside,
        _ => Unseen::Missing,
    }
}
