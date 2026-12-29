//! `read_document` with its path, and the text lookup of the agent turn
//! builders (DCL-FR-NCBQ, DCL-FR-BAQY, AGC-FR-PEXY, AGC-FR-QKUE).

use super::*;
use crate::documents::model::DocumentsError;
use crate::documents::text_lookup::{text_in, ReferenceText};

// DCL-FR-NCBQ: `read_document` returns the normalised absolute path of the
// document beside its text.
#[test]
fn read_document_returns_the_normalised_path() {
    let docs = Docs::new();
    docs.write("refs/a.md", "# Title");
    docs.add_folder("refs");
    docs.refresh();
    let read = docs.collection.read_document(&docs.fs, &docs.id_of("refs/a.md")).unwrap();
    let expected = crate::documents::normalise_path(&docs.path_of("refs/a.md"));
    assert_eq!(read.path, expected);
    let json = serde_json::to_value(&read).unwrap();
    assert_eq!(json["path"], serde_json::json!(expected));
}

// AGC-FR-PEXY: the lookup gives the file name and the full text of a Markdown
// document and the extracted text of a PDF.
#[test]
fn the_text_lookup_gives_the_name_and_the_text() {
    let docs = Docs::new();
    docs.write("refs/a.md", "# Title\n\nbody");
    docs.write("refs/b.pdf", "extracted pdf text");
    docs.add_folder("refs");
    docs.refresh();
    assert_eq!(
        text_in(&docs.collection, &docs.fs, &docs.log, &docs.id_of("refs/a.md")),
        Ok(ReferenceText {
            name: "a.md".into(),
            text: "# Title\n\nbody".into(),
            ..Default::default()
        })
    );
    assert_eq!(
        text_in(&docs.collection, &docs.fs, &docs.log, &docs.id_of("refs/b.pdf")),
        Ok(ReferenceText {
            name: "b.pdf".into(),
            text: "extracted pdf text".into(),
            ..Default::default()
        })
    );
}

// DCL-FR-BAQY / AGC-FR-QKUE: the lookup reads through the documents instance,
// so a filesystem state with no documents instance reads nothing. An id the
// collection does not hold and an unavailable document are typed refusals.
#[test]
fn the_text_lookup_reads_through_the_documents_instance() {
    let docs = Docs::new();
    docs.write("refs/a.md", "text");
    docs.add_folder("refs");
    docs.refresh();
    let id = docs.id_of("refs/a.md");
    let bare = FsAccessState::default();
    assert_eq!(text_in(&docs.collection, &bare, &docs.log, &id), Err(DocumentsError::Unavailable));
    assert_eq!(
        text_in(&docs.collection, &docs.fs, &docs.log, "doc-ffffffffffffffffffffffffffffffff"),
        Err(DocumentsError::UnknownDocument)
    );
    std::fs::remove_file(docs.root.join("refs/a.md")).unwrap();
    docs.refresh();
    assert_eq!(
        text_in(&docs.collection, &docs.fs, &docs.log, &id),
        Err(DocumentsError::UnknownDocument)
    );
}

// CMS-FR-VETN: the available ids of a snapshot are the documents whose status
// is available, and no other.
#[test]
fn the_available_ids_leave_out_an_unavailable_document() {
    let docs = Docs::new();
    docs.write("refs/a.md", "text");
    docs.write("refs/b.md", "text");
    docs.add_file("refs/a.md");
    docs.add_file("refs/b.md");
    docs.refresh();
    let (a, b) = (docs.id_of("refs/a.md"), docs.id_of("refs/b.md"));
    assert_eq!(docs.snapshot().available_ids(), [a.clone(), b.clone()].into());
    std::fs::remove_file(docs.root.join("refs/b.md")).unwrap();
    docs.refresh();
    let snapshot = docs.snapshot();
    assert!(snapshot.documents.iter().any(|d| d.id == b), "the file source stays listed");
    assert_eq!(snapshot.available_ids(), [a].into());
}

// AGC-FR-QKUE: with no lookup installed and no test document, the lookup
// answers that no project is open; a test document is served as given.
#[test]
fn the_text_lookup_serves_test_documents_and_refuses_without_a_project() {
    let id = "doc-00000000000000000000000000000001";
    crate::documents::clear_test_documents();
    assert_eq!(crate::documents::reference_text(id), Err(DocumentsError::NoProjectOpen));
    let doc = ReferenceText { name: "n.md".into(), text: "t".into(), ..Default::default() };
    crate::documents::set_test_document(id, Ok(doc.clone()));
    assert_eq!(crate::documents::reference_text(id), Ok(doc));
    crate::documents::set_test_document(id, Err(DocumentsError::Unavailable));
    assert_eq!(crate::documents::reference_text(id), Err(DocumentsError::Unavailable));
    crate::documents::clear_test_documents();
}
