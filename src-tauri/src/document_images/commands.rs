//! The command that reads an image for a view (DIM-FR-IIQW, DIM-FR-VLXU).

use base64::Engine as _;
use serde::Serialize;

use super::{Place, Unseen};
use crate::fs::RootFs;
use crate::log_fields;
use crate::logging::{log_debug, Domain, LogBuffer, LogSink, BUFFER};
use crate::project::ProjectState;

pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";

/// DIM-FR-IIQW: what a view draws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentImage {
    pub media_type: String,
    /// Base64 of the bytes.
    pub data: String,
}

/// DIM-FR-HAYG: the root and the path in it of a document, or `None` for a
/// document outside the project. The plan file is in the synthesis root.
pub fn document_in(root: &RootFs, document: &str) -> Option<(RootFs, String)> {
    let path = std::path::Path::new(document);
    let relative = match path.is_absolute() {
        true => crate::scanning::to_forward(path.strip_prefix(root.path()).ok()?),
        false => document.to_string(),
    };
    Some((crate::delivery::plan_file::root_of(root, &relative), relative))
}

/// DIM-FR-IIQW: the image that `destination` names in `document`.
pub fn read_image_for_view(
    root: &RootFs,
    document: Option<&str>,
    destination: &str,
) -> Result<DocumentImage, Unseen> {
    let (root, document) = match document {
        Some(document) => {
            let (root, path) = document_in(root, document).ok_or(Unseen::Outside)?;
            (root, Some(path))
        }
        None => (root.clone(), None),
    };
    let file = Place::of(root.access(), root.path(), document.as_deref()).read(destination)?;
    Ok(DocumentImage {
        media_type: file.media_type.to_string(),
        data: base64::engine::general_purpose::STANDARD.encode(file.bytes),
    })
}

/// DIM contract surface: `"read document image (document, destination)"`.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn read_document_image<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    document: Option<String>,
    destination: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DocumentImage, String> {
    let root = project.require_root().ok();
    serve(&app, &BUFFER, root.as_ref(), document.as_deref(), &destination)
}

/// DIM-FR-VLXU: the answer of the command on the root of the open project.
pub(crate) fn serve<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    root: Option<&RootFs>,
    document: Option<&str>,
    destination: &str,
) -> Result<DocumentImage, String> {
    let root = root.ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    read_image_for_view(root, document, destination).map_err(|unseen| {
        // The code alone. The destination is text of the document.
        log_debug(
            sink,
            buffer,
            &[Domain::Backend],
            "document image not served",
            log_fields! { "error" => unseen.code() },
        );
        unseen.code().to_string()
    })
}
