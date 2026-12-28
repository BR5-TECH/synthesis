//! A new document file of the project: the one write that the tool
//! `create_document` (`CDT-create-document-tool.md` CDT-FR-GVTB, CDT-FR-WNAY)
//! and the save of a surface document (`AUI-agent-ui-surfaces.md` AUI-FR-DEVS)
//! share. It never touches a file that exists, and it commits nothing.

use crate::fs::{CreateMode, FsError, RootFs};
use crate::scanning::{self, ArtifactType, Scope};
use crate::tools::propose_prompt_changes::is_project_relative;

/// Why no file was made. After each one, no new file remains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewDocumentError {
    /// The path is not one of the project, or is in `.synthesis` or in Git
    /// metadata.
    BadPath,
    /// A file or a folder stands there.
    Exists,
    /// The write failed.
    Failed,
}

/// CDT-FR-WNAY: a path of the project outside the folder with the data of the
/// application. `FsAccess` refuses the Git metadata itself (FSA-FR-MJWX).
pub fn is_document_path(path: &str) -> bool {
    let first = path.split(['/', '\\']).next().unwrap_or_default();
    let is_own = first.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".synthesis");
    is_project_relative(path) && !is_own
}

/// CDT-FR-GVTB: make the file with its text and the folders that are missing.
pub fn write_new(root: &RootFs, path: &str, content: &str) -> Result<(), NewDocumentError> {
    if !is_document_path(path) {
        return Err(NewDocumentError::BadPath);
    }
    root.create_file(path, CreateMode::Exclusive).map_err(|error| match error {
        FsError::AlreadyExists { .. } => NewDocumentError::Exists,
        FsError::GitMetadata { .. } | FsError::PathEscape { .. } => NewDocumentError::BadPath,
        _ => NewDocumentError::Failed,
    })?;
    if content.is_empty() {
        return Ok(());
    }
    let text = crate::project_settings::line_endings_for(root).normalize(content);
    root.write_text_atomic(path, &text).map_err(|_| {
        remove(root, path);
        NewDocumentError::Failed
    })
}

/// CDT-FR-LSHO, AUI-FR-WFEN: a file that nothing gives a type is a document, so
/// that its text can be edited here.
pub fn type_as_document(root: &RootFs, path: &str) -> Result<(), NewDocumentError> {
    if crate::artifacts::resolved_type(root, path).is_some() {
        return Ok(());
    }
    scanning::assign(root, path, ArtifactType::Doc, Scope::File)
        .map_err(|_| NewDocumentError::Failed)
}

/// Take back a file that `write_new` made.
pub fn remove(root: &RootFs, path: &str) {
    let _ = root.delete_under(root.path(), path, false);
}
