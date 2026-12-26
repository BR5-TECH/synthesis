//! The Documents collection (`DCL-documents-collection.md`): the reference
//! documents a user selects for a project — PDF, Markdown, and text files,
//! wherever they live — so that the user and conversational agents can read
//! them.
//!
//! The collection stores references to the selected files and folders and
//! nothing else. It reads them only through the documents instance of
//! `FSA-filesystem-access.md`, which reaches the selected paths read-only.
//!
//! - `model.rs`: the payload types, the typed errors, and the path rules.
//! - `discovery.rs`: the walk over the sources.
//! - `manager.rs`: the state of the collection and its refresh.
//! - `reading.rs`: reads of one document and the session PDF text cache.
//! - `watcher.rs`: the watch over the selected paths.
//! - `typed.rs`: the type sources, read from the `doc` assignments of the
//!   active worktree.
//! - `lifecycle.rs`: the collection on the application.
//! - `commands.rs`: the Tauri commands.
//! - `text_lookup.rs`: the text of one document for a caller with no
//!   application handle, the agent turn builders (AGC-FR-PEXY).

pub mod commands;
mod discovery;
pub mod lifecycle;
pub mod log;
pub mod manager;
pub mod model;
pub mod reading;
mod text_lookup;
mod typed;
pub mod watch_pump;
pub mod watcher;

#[cfg(test)]
pub(crate) mod tests;

pub use lifecycle::request_refresh;
pub use manager::DocumentsCollection;
pub use model::{
    document_id, format_of, normalise_path, Availability, DocumentEntry, DocumentFormat,
    DocumentPdf, DocumentSource, DocumentText, DocumentsError, DocumentsSnapshot,
    PickDocumentSourcesResult, PickMode, SourceKind, SourceOrigin, SourceReason, StoredSource,
};
pub use reading::IndexDocument;
#[cfg(test)]
pub use text_lookup::{clear_test_documents, set_test_document};
pub use text_lookup::{install_text_lookup, reference_text, ReferenceText};
pub use typed::TypeSources;
pub use watcher::DocumentsWatcher;

/// DCL-FR-QKJO: the id of the document with this absolute path.
pub fn id_of_path(path: &str) -> String {
    model::document_id(&model::normalise_path(path))
}
