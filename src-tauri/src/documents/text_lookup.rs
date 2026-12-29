//! The text of one document for a caller with no application handle: the agent
//! turn builders (AGC-FR-PEXY, AGC-FR-DWOM).
//!
//! The lookup is installed once at application setup. It reads through the
//! project's `DocumentsCollection` and `document_text`, so every read goes
//! through the read-only documents instance (DCL-FR-BAQY).

use super::log::DocLog;
use super::manager::DocumentsCollection;
use super::model::DocumentsError;
use crate::fs::FsAccessState;

/// The file name and the full text of one document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReferenceText {
    pub name: String,
    pub text: String,
    /// DCL-FR-HYAF: the path in the project, for a document that is in it.
    pub project_path: Option<String>,
}

type TextLookup = Box<dyn Fn(&str) -> Result<ReferenceText, DocumentsError> + Send + Sync>;

static TEXT_LOOKUP: std::sync::OnceLock<TextLookup> = std::sync::OnceLock::new();

/// The documents a test gives the lookup. A process-wide list, because a turn
/// builds its input on its own thread; nextest runs each test in its own
/// process.
#[cfg(test)]
type TestDocument = (String, Result<ReferenceText, DocumentsError>);

#[cfg(test)]
static TEST_DOCUMENTS: std::sync::Mutex<Vec<TestDocument>> = std::sync::Mutex::new(Vec::new());

/// AGC-FR-PEXY: give the turn builders a way to read a document of the
/// collection of the project of the running code. Installed once, at
/// application setup.
pub fn install_text_lookup<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    let _ = TEXT_LOOKUP.set(Box::new(move |id: &str| {
        let collection =
            crate::project_scope::ProjectStores::try_project_store::<DocumentsCollection>(&app)
                .ok_or(DocumentsError::NoProjectOpen)?;
        let fs = crate::fs::project_fs_state(&app).ok_or(DocumentsError::NoProjectOpen)?;
        text_in(&collection, &fs, &app, id)
    }));
}

/// The file name and the text of `id`, read through `document_text` and so
/// through the documents instance of `fs`.
pub(super) fn text_in(
    collection: &DocumentsCollection,
    fs: &FsAccessState,
    log: &dyn DocLog,
    id: &str,
) -> Result<ReferenceText, DocumentsError> {
    let entry = collection.resolve_document(id)?;
    let text = collection.document_text(fs, log, id)?;
    Ok(ReferenceText { name: entry.name, text, project_path: entry.project_path })
}

/// A document for the lookup of the current test process.
#[cfg(test)]
pub fn set_test_document(id: &str, document: Result<ReferenceText, DocumentsError>) {
    let mut docs = TEST_DOCUMENTS.lock().unwrap_or_else(|e| e.into_inner());
    docs.retain(|(known, _)| known != id);
    docs.push((id.to_string(), document));
}

/// The test documents are cleared for the next test.
#[cfg(test)]
pub fn clear_test_documents() {
    TEST_DOCUMENTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// AGC-FR-PEXY / AGC-FR-QKUE: the file name and the text of a document of the
/// collection, or the typed reason it could not be read. With no lookup
/// installed, no project is open.
pub fn reference_text(id: &str) -> Result<ReferenceText, DocumentsError> {
    #[cfg(test)]
    {
        let found = TEST_DOCUMENTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, document)| document.clone());
        if let Some(document) = found {
            return document;
        }
    }
    match TEXT_LOOKUP.get() {
        Some(lookup) => lookup(id),
        None => Err(DocumentsError::NoProjectOpen),
    }
}
