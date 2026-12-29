//! The material of a `document` target (AGC-FR-PEXY, AGC-FR-QKUE).
//!
//! The section `reference_document` holds the text of one document of the
//! Documents collection, read through `document_text` at dispatch. Its
//! attributes are the file name and the document id, and never the path.

use super::*;

/// AGC-FR-QKUE / CVL-FR-AAPA: whether a section is the notice of a document that
/// could not be read. It holds no text of the document, so the context split
/// does not count it as the document.
pub(in crate::agent_conversations) fn is_unreadable_document(section: &InputSection) -> bool {
    section.tag == TAG_REFERENCE_DOCUMENT
        && !section.attributes.iter().any(|(k, _)| k == "document")
}

/// The character offset of the UTF-16 code unit offset `units` into `text`.
///
/// A fragment's offsets are positions in the text as the frontend holds it,
/// which counts UTF-16 code units, and [`fit`] counts characters. The two
/// differ for every character outside the Basic Multilingual Plane, an emoji
/// for one. An offset inside such a character is that character's own.
pub(in crate::agent_conversations) fn char_offset_of_utf16(text: &str, units: usize) -> usize {
    let mut seen = 0usize;
    for (index, c) in text.chars().enumerate() {
        if seen >= units {
            return index;
        }
        seen += c.len_utf16();
        if seen > units {
            return index;
        }
    }
    text.chars().count()
}

/// AGC-FR-QKUE: the text of a section whose document could not be read.
pub(in crate::agent_conversations) fn unreadable_document_line(document_id: &str) -> String {
    format!(
        "[The reference document {document_id} could not be read. It is not in the collection, \
         it is unavailable, or its text cannot be read. Its text is not included.]"
    )
}

/// AGC-FR-PEXY: the `reference_document` section of `document_id`, whole where
/// it fits the bound of AGC-FR-XHHT, and fitted on the terms of the `artifact`
/// section where it does not. `fragment` is in UTF-16 code units, as the
/// frontend stores it. AGC-FR-QKUE: a document that cannot be read gives a
/// section that names the id, says so, and holds no text.
pub(in crate::agent_conversations) fn document_material(
    root: &crate::fs::RootFs,
    document_id: &str,
    fragment: Option<(usize, usize)>,
    budget: &DocumentBudget,
) -> Material {
    match crate::documents::reference_text(document_id) {
        Ok(document) => {
            let fragment = fragment.map(|(start, end)| {
                (
                    char_offset_of_utf16(&document.text, start),
                    char_offset_of_utf16(&document.text, end),
                )
            });
            let markdown = crate::document_images::is_markdown(&document.name);
            let attributes = vec![
                ("document".to_string(), document.name),
                ("id".to_string(), document_id.to_string()),
            ];
            // AGC-FR-FYVS, AGC-FR-MOQP: as for a file of the project.
            let reduced = crate::document_images::reduce(&document.text);
            let fragment =
                fragment.map(|(from, to)| (reduced.offset_of(from), reduced.offset_of(to)));
            let place = document.project_path.as_deref().map(|path| {
                crate::document_images::Place::of(root.access(), root.path(), Some(path))
            });
            let with_images = |text: &str, prefix: &str, suffix: &str| {
                document_material_images::image_parts(
                    text,
                    prefix,
                    suffix,
                    &reduced,
                    place.as_ref(),
                )
            };
            let parts: PartsOf<'_> = match markdown {
                true => &with_images,
                false => &text_parts,
            };
            let mut material = fitted(&reduced.text, fragment, budget, attributes, parts, ("", ""));
            if let Some(section) = material.section.as_mut() {
                section.tag = TAG_REFERENCE_DOCUMENT.to_string();
            }
            material
        }
        Err(error) => {
            // CMS-FR-NORF: an id of any other form is never shown or logged, so a
            // caller's text that names a path reaches neither.
            let document_id =
                if crate::comments::is_document_id(document_id) { document_id } else { "invalid" };
            crate::logging::log_warn(
                &crate::logging::Unpublished,
                &crate::logging::BUFFER,
                &[crate::logging::Domain::Ai, crate::logging::Domain::Backend],
                "a reference document could not be read for the agent material",
                crate::log_fields! { "documentId" => document_id, "error" => error.code() },
            );
            let section = InputSection {
                tag: TAG_REFERENCE_DOCUMENT.to_string(),
                attributes: vec![("id".to_string(), document_id.to_string())],
                body: unreadable_document_line(document_id),
                truncated: false,
                parts: Vec::new(),
            };
            Material { section: Some(section), document: None }
        }
    }
}
