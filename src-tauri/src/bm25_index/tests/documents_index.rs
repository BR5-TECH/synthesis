//! The `documents` index (BMI-FR-02, BMI-FR-05, BMI-FR-WBKZ, BMI-FR-FGGU,
//! BMI-FR-MWNQ, BMI-FR-NEIW).

use super::*;

fn document(id: &str, text: &str, plain_text: bool) -> SourceFile {
    SourceFile {
        index: IndexId::Documents,
        file: FileRef::document(id),
        text: Ok(text.to_string()),
        plain_text,
        revision: None,
    }
}

// BMI-FR-02: there are exactly thirteen indexes, and the documents index is one
// of them.
#[test]
fn there_are_thirteen_indexes_and_documents_is_one() {
    assert_eq!(IndexId::ALL.len(), 13);
    assert!(IndexId::ALL.contains(&IndexId::Documents));
    assert_eq!(IndexId::Documents.as_str(), "documents");
    assert_eq!(serde_json::to_value(IndexId::Documents).unwrap(), serde_json::json!("documents"));
    assert!(!IndexId::Documents.is_artifact_index(), "no scan node id");
}

// BMI-FR-02, BMI-FR-03: a Document file belongs to no artifact index. Its text
// reaches the documents index through the Documents collection alone.
#[test]
fn a_doc_file_belongs_to_no_artifact_index() {
    use crate::scanning::ArtifactType;
    assert_eq!(IndexId::for_artifact_type(ArtifactType::Doc), None);
    assert_eq!(IndexId::for_artifact_type(ArtifactType::Spec), Some(IndexId::Spec));
}

// BMI-FR-02, BMI-FR-03, ASC-FR-02: an Architecture file belongs to the
// `architecture` index, which is one of the thirteen and is fed by the scan.
#[test]
fn an_architecture_file_belongs_to_the_architecture_index() {
    use crate::scanning::ArtifactType;
    assert_eq!(IndexId::for_artifact_type(ArtifactType::Architecture), Some(IndexId::Architecture));
    assert!(IndexId::ALL.contains(&IndexId::Architecture));
    assert_eq!(IndexId::Architecture.as_str(), "architecture");
    assert_eq!(
        serde_json::to_value(IndexId::Architecture).unwrap(),
        serde_json::json!("architecture")
    );
    assert!(IndexId::Architecture.is_artifact_index(), "a scan node id");
}

// BMI-FR-05, BMI-FR-FGGU: a Markdown document is cut at its headings, and a text
// or PDF document is cut at blank lines only, so a `#` line is not a section.
#[test]
fn markdown_is_cut_at_headings_and_plain_text_is_not() {
    let text = "# One\n\nalpha words\n\n# Two\n\nbeta words\n";
    let index = pass(
        &IndexSet::default(),
        vec![document("doc-md", text, false), document("doc-txt", text, true)],
        PassScope::DOCUMENTS,
    );
    let chunks = |id: &str| {
        index
            .files
            .iter()
            .find(|((i, f), _)| *i == IndexId::Documents && f.path == id)
            .map(|(_, entry)| entry.chunk_count)
            .unwrap()
    };
    assert_eq!(chunks("doc-md"), 2);
    assert_eq!(chunks("doc-txt"), 1);
}

// BMI-FR-FGGU: a hit carries the document id in `document_id` and in `path`, and
// no other field names a document or a filesystem path.
#[test]
fn a_hit_carries_the_document_id() {
    let index = pass(
        &IndexSet::default(),
        vec![document("doc-0123", "the quokka is a small marsupial", true)],
        PassScope::DOCUMENTS,
    );
    let hits = search_snapshot(&index, &[IndexId::Documents], "quokka", 5);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].index, IndexId::Documents);
    assert_eq!(hits[0].document_id.as_deref(), Some("doc-0123"));
    assert_eq!(hits[0].path, "doc-0123");
    assert_eq!(hits[0].node_id, None);
    assert_eq!(hits[0].draft_id, None);
    assert_eq!(hits[0].note_id, None);
    let json = serde_json::to_value(&hits[0]).unwrap();
    assert_eq!(json["documentId"], "doc-0123");
}

// BMI-FR-02: another index's text does not change the documents index's
// results, and a query for other indexes returns no document.
#[test]
fn the_documents_index_is_separate_from_the_others() {
    let index = pass(
        &IndexSet::default(),
        vec![
            document("doc-1", "gecko lizards climb walls", true),
            artifact(IndexId::Spec, "specs/a.md", "# Gecko\n\ngecko lizards climb walls"),
        ],
        PassScope::ALL,
    );
    let only_documents = search_snapshot(&index, &[IndexId::Documents], "gecko", 10);
    assert_eq!(only_documents.len(), 1);
    assert_eq!(only_documents[0].index, IndexId::Documents);
    let only_specs = search_snapshot(&index, &[IndexId::Spec], "gecko", 10);
    assert_eq!(only_specs.len(), 1);
    assert_eq!(only_specs[0].index, IndexId::Spec);
}

// BMI-FR-MWNQ: a changed text replaces a document's chunks whole, an unchanged one
// is left, and a document no longer supplied loses its chunks. A pass of another
// scope leaves the documents index as it was.
#[test]
fn a_documents_pass_replaces_adds_and_removes() {
    let first = pass(
        &IndexSet::default(),
        vec![document("doc-a", "wombat burrow", true), document("doc-b", "echidna spines", true)],
        PassScope::DOCUMENTS,
    );
    assert_eq!(first.file_count(IndexId::Documents), 2);

    let (second, stats) = pass_with_stats(
        &first,
        vec![document("doc-a", "numbat termites", true), document("doc-b", "echidna spines", true)],
        PassScope::DOCUMENTS,
    );
    assert_eq!(stats.files_unchanged, 1);
    assert!(search_snapshot(&second, &[IndexId::Documents], "wombat", 5).is_empty());
    assert_eq!(search_snapshot(&second, &[IndexId::Documents], "numbat", 5).len(), 1);

    let third =
        pass(&second, vec![document("doc-b", "echidna spines", true)], PassScope::DOCUMENTS);
    assert_eq!(third.file_count(IndexId::Documents), 1);
    assert!(search_snapshot(&third, &[IndexId::Documents], "numbat", 5).is_empty());

    // A drafts-only pass sees no document source and removes none.
    let fourth = pass(&third, Vec::new(), PassScope::DRAFTS);
    assert_eq!(fourth.file_count(IndexId::Documents), 1);
    assert!(PassScope::DOCUMENTS.covers(IndexId::Documents));
    assert!(!PassScope::DRAFTS.covers(IndexId::Documents));
    assert!(PassScope::ALL.covers(IndexId::Documents));
}

// BMI-FR-WBKZ: a document with no text, or an unreadable one, is skipped rather
// than fatal, and drops what the index held for it.
#[test]
fn a_skipped_document_loses_its_chunks() {
    let first = pass(
        &IndexSet::default(),
        vec![document("doc-a", "ibex horns", true)],
        PassScope::DOCUMENTS,
    );
    let second = pass(
        &first,
        vec![SourceFile {
            index: IndexId::Documents,
            file: FileRef::document("doc-a"),
            text: Err("has no extractable text".to_string()),
            plain_text: true,
            revision: None,
        }],
        PassScope::DOCUMENTS,
    );
    assert_eq!(second.file_count(IndexId::Documents), 0);
}

// BMI-FR-NEIW: the part of a snapshot that survives a new content root holds the
// documents index and nothing else.
#[test]
fn only_the_documents_part_survives_a_new_root() {
    let full = pass(
        &IndexSet::default(),
        vec![
            document("doc-a", "ibex horns", true),
            artifact(IndexId::Spec, "specs/a.md", "# Ibex\n\nibex horns"),
        ],
        PassScope::ALL,
    );
    let kept = full.only_documents();
    assert_eq!(kept.file_count(IndexId::Documents), 1);
    assert_eq!(kept.file_count(IndexId::Spec), 0);
    assert_eq!(search_snapshot(&kept, &[IndexId::Documents], "ibex", 5).len(), 1);
    assert!(search_snapshot(&kept, &[IndexId::Spec], "ibex", 5).is_empty());
}

// EMB-FR-JIJH, BMI-FR-NEIW: whether the documents part was read from the
// collection goes with that part across a new content root, and a pass that
// does not cover the documents keeps it.
#[test]
fn the_documents_read_flag_goes_with_the_documents_part() {
    let mut full = pass(
        &IndexSet::default(),
        vec![document("doc-a", "ibex horns", true)],
        PassScope::DOCUMENTS,
    );
    assert!(!full.documents_fed(), "no collection was read");
    full.documents_fed = true;
    assert!(full.only_documents().documents_fed());
    assert!(pass(&full, Vec::new(), PassScope::DRAFTS).documents_fed());
}

/// A document source at `revision`, with `text` or, for `None`, the marker of a
/// document the collection did not read because it was unchanged.
fn revised(id: &str, revision: &str, text: Option<&str>) -> SourceFile {
    SourceFile {
        index: IndexId::Documents,
        file: FileRef::document(id),
        text: text.map(str::to_string).ok_or_else(|| "is unchanged".to_string()),
        plain_text: true,
        revision: Some(revision.to_string()),
    }
}

// BMI-FR-MWFJ: a document whose revision the index holds keeps its chunks, and
// its text is not looked at. A new revision with new text replaces them.
#[test]
fn a_document_with_a_held_revision_keeps_its_chunks() {
    let first = pass(
        &IndexSet::default(),
        vec![revised("doc-a", "r1", Some("wombat burrow"))],
        PassScope::DOCUMENTS,
    );
    assert_eq!(first.document_revisions().get("doc-a").map(String::as_str), Some("r1"));

    let (second, stats) =
        pass_with_stats(&first, vec![revised("doc-a", "r1", None)], PassScope::DOCUMENTS);
    assert_eq!(stats.files_unchanged, 1);
    assert_eq!(stats.files_skipped, 0);
    assert_eq!(search_snapshot(&second, &[IndexId::Documents], "wombat", 5).len(), 1);

    let third =
        pass(&second, vec![revised("doc-a", "r2", Some("numbat termites"))], PassScope::DOCUMENTS);
    assert!(search_snapshot(&third, &[IndexId::Documents], "wombat", 5).is_empty());
    assert_eq!(search_snapshot(&third, &[IndexId::Documents], "numbat", 5).len(), 1);
    assert_eq!(third.document_revisions().get("doc-a").map(String::as_str), Some("r2"));
}

// BMI-FR-MWFJ: a new revision with the same text keeps the chunks and records
// the new revision, so the next pass does not read the document again.
#[test]
fn a_new_revision_with_the_same_text_records_the_revision() {
    let first = pass(
        &IndexSet::default(),
        vec![revised("doc-a", "r1", Some("wombat burrow"))],
        PassScope::DOCUMENTS,
    );
    let (second, stats) = pass_with_stats(
        &first,
        vec![revised("doc-a", "r2", Some("wombat burrow"))],
        PassScope::DOCUMENTS,
    );
    assert_eq!(stats.files_unchanged, 1);
    assert_eq!(second.document_revisions().get("doc-a").map(String::as_str), Some("r2"));

    let (third, stats) =
        pass_with_stats(&second, vec![revised("doc-a", "r2", None)], PassScope::DOCUMENTS);
    assert_eq!(stats.files_unchanged, 1);
    assert_eq!(search_snapshot(&third, &[IndexId::Documents], "wombat", 5).len(), 1);
}

// BMI-FR-MWFJ: the marker of an unchanged document whose revision the index
// does not hold is a skip. The document is never indexed with empty text.
#[test]
fn an_unread_document_the_index_does_not_hold_is_skipped() {
    let first = pass(
        &IndexSet::default(),
        vec![revised("doc-a", "r1", Some("wombat burrow"))],
        PassScope::DOCUMENTS,
    );
    let (second, stats) =
        pass_with_stats(&first, vec![revised("doc-a", "r9", None)], PassScope::DOCUMENTS);
    assert_eq!(stats.files_skipped, 1);
    assert_eq!(second.file_count(IndexId::Documents), 0);
    assert!(second.document_revisions().is_empty());
}

// BMI-FR-MWFJ: only the `documents` index holds revisions.
#[test]
fn only_documents_carry_a_revision() {
    let index = pass(
        &IndexSet::default(),
        vec![document("doc-a", "wombat", true), revised("doc-b", "r1", Some("echidna"))],
        PassScope::DOCUMENTS,
    );
    let held = index.document_revisions();
    assert_eq!(held.len(), 1);
    assert_eq!(held.get("doc-b").map(String::as_str), Some("r1"));
}
