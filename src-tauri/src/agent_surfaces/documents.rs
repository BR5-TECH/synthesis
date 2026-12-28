//! The documents of a surface (`AUI-agent-ui-surfaces.md` AUI-FR-KVWC to
//! AUI-FR-WQPJ): the report that an agent showed as a `Document`, read for an
//! export, and saved as a file of the project.

use serde_json::Value;

use super::*;
use crate::fs::RootFs;
use crate::log_fields;
use crate::logging::{self, Domain, LogBuffer, LogSink};
use crate::new_document::{self, NewDocumentError};
use crate::scanning::{self, TreeNode};

pub const ERR_DOCUMENT_NOT_FOUND: &str = "document_not_found";
pub const ERR_INVALID_NAME: &str = "invalid_name";
pub const ERR_ALREADY_EXISTS: &str = "already_exists";
pub const ERR_OUTSIDE_PROJECT: &str = "outside_project";

/// AUI-FR-KVWC: the names of one `Document` of a surface.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceDocumentRef {
    pub surface_id: String,
    pub component_id: String,
}

/// AUI-FR-KVWC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceDocument {
    pub title: String,
    pub source: String,
}

/// AUI-FR-KVWC: the document that `named` names in the current state of its
/// surface. `store` holds the conversation.
pub fn surface_document(
    store: &RootFs,
    named: &SurfaceDocumentRef,
) -> Result<SurfaceDocument, String> {
    let surface = store::get_impl(store, &named.surface_id)?;
    let components = surface.current().components;
    let text = |component: &Value, key: &str| {
        component.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
    };
    components
        .iter()
        .find(|c| text(c, "id") == named.component_id && text(c, "component") == "Document")
        .map(|c| SurfaceDocument { title: text(c, "title"), source: text(c, "source") })
        .ok_or_else(|| ERR_DOCUMENT_NOT_FOUND.to_string())
}

/// AUI-FR-LPPX: the project-relative path of the new file.
fn path_of(location: Option<&str>, name: &str) -> Result<String, &'static str> {
    let name = name.trim();
    let stem = name.len().checked_sub(3).and_then(|at| name.split_at_checked(at));
    let markdown = stem.is_some_and(|(stem, extension)| {
        !stem.trim().is_empty() && extension.eq_ignore_ascii_case(".md")
    });
    if !markdown || name.contains(['/', '\\']) {
        return Err(ERR_INVALID_NAME);
    }
    let path = match location.map(|l| l.trim().trim_end_matches('/')).filter(|l| !l.is_empty()) {
        Some(folder) => format!("{folder}/{name}"),
        None => name.to_string(),
    };
    new_document::is_document_path(&path).then_some(path).ok_or(ERR_OUTSIDE_PROJECT)
}

/// AUI-FR-DEVS, AUI-FR-LPPX, AUI-FR-WFEN: write the document to a new file of
/// `project`. Returns the node of the file and the count of its bytes.
pub(crate) fn save_in(
    store: &RootFs,
    project: &RootFs,
    named: &SurfaceDocumentRef,
    location: Option<&str>,
    name: &str,
) -> Result<(TreeNode, usize), String> {
    let document = surface_document(store, named)?;
    let path = path_of(location, name)?;
    let failed = |error| {
        match error {
            NewDocumentError::BadPath => ERR_OUTSIDE_PROJECT,
            NewDocumentError::Exists => ERR_ALREADY_EXISTS,
            NewDocumentError::Failed => ERR_WRITE_FAILED,
        }
        .to_string()
    };
    new_document::write_new(project, &path, &document.source).map_err(failed)?;
    new_document::type_as_document(project, &path).map_err(|error| {
        new_document::remove(project, &path);
        failed(error)
    })?;
    let node = scanning::node_at(project, &path).unwrap_or_else(|| TreeNode::plain_file(&path));
    Ok((node, document.source.len()))
}

/// `save_in` with its log record (AUI-FR-WQPJ), which holds no name and no
/// location (AUI-FR-DNZK).
pub(crate) fn save_with<S: LogSink + Clone + Send + 'static>(
    sink: &S,
    buffer: &'static LogBuffer,
    named: &SurfaceDocumentRef,
    save: impl FnOnce() -> Result<(TreeNode, usize), String>,
) -> Result<TreeNode, String> {
    match save() {
        Ok((node, bytes)) => {
            logging::log_info(
                sink,
                buffer,
                &[Domain::Backend],
                "surface document saved",
                log_fields! { "surfaceId" => &named.surface_id, "bytes" => bytes },
            );
            Ok(node)
        }
        Err(error) => {
            logging::log_warn(
                sink,
                buffer,
                &[Domain::Backend],
                "surface document not saved",
                log_fields! { "surfaceId" => &named.surface_id, "error" => &error },
            );
            Err(error)
        }
    }
}
