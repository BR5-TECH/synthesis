//! The `documents` index (`BMI-bm25-indexing.md` BMI-FR-WBKZ, BMI-FR-FGGU,
//! BMI-FR-MWNQ).
//!
//! The documents arrive already read, on the internal channel of
//! `DCL-documents-collection.md`: file text for a `markdown` or `text` document,
//! and the text `pdf_extract` found for a `pdf` one. This module performs no
//! read of its own (BMI-FR-26), and it holds no filesystem path: a document is
//! named by its id.

use std::collections::HashMap;

use crate::project_scope::ProjectStores;

use crate::documents::{DocumentFormat, DocumentsCollection};

use super::{Cut, FileRef, IndexId, SourceFile, MAX_FILE_BYTES};

/// The skip reason of a document the collection did not read because it was
/// unchanged (BMI-FR-MWFJ).
const UNCHANGED: &str = "is unchanged";

/// BMI-FR-WBKZ: one source per available document of the collection.
///
/// A document with no text, and one over the ceiling of BMI-FR-09, comes back as
/// a skip with a fixed reason, so the pass drops what the index held for it and
/// carries on. An unavailable document, and one that left the collection, is not
/// listed at all, so a pass removes its chunks (BMI-FR-MWNQ).
///
/// BMI-FR-MWFJ: `held` is the revision the index holds for each document. A
/// document that comes back unchanged keeps its chunks, and its text is
/// neither read nor hashed.
pub(super) fn collect_documents<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    held: &HashMap<String, String>,
) -> Vec<SourceFile> {
    let (Some(collection), Some(fs)) =
        (app.try_project_store::<DocumentsCollection>(), crate::fs::project_fs_state(app))
    else {
        return Vec::new();
    };
    // DCL-FR-MSHW: with no project open or an unreadable store the collection
    // refuses, and the index is left with no documents.
    let documents = match collection.documents_for_index(&fs, app, held) {
        Ok(documents) => documents,
        Err(error) => {
            crate::documents::log::DocLog::log(
                app,
                crate::logging::LogLevel::Warn,
                "documents index pass has no documents",
                crate::log_fields! { "error" => error.code() },
            );
            return Vec::new();
        }
    };
    documents
        .into_iter()
        .map(|document| SourceFile {
            index: IndexId::Documents,
            file: FileRef::document(document.id),
            text: match document.text {
                Some(Ok(text)) if text.len() as u64 > MAX_FILE_BYTES => {
                    Err(format!("exceeds the {MAX_FILE_BYTES}-byte ceiling"))
                }
                Some(Ok(text)) => Ok(text),
                Some(Err(reason)) => Err(reason.to_string()),
                // The revision matches what the index holds, so `reconcile`
                // keeps the chunks before it looks at the text. Should it
                // not, the document is skipped, never indexed empty.
                None => Err(UNCHANGED.to_string()),
            },
            cut: match document.format {
                DocumentFormat::Markdown => Cut::Markdown,
                DocumentFormat::Text => Cut::Text(document.name),
                DocumentFormat::Pdf => Cut::Pdf(document.name),
            },
            revision: document.revision,
        })
        .collect()
}
