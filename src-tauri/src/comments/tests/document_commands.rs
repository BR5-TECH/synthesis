//! The commands of a `document` owner, called as the window calls them
//! (CMS-FR-GGQZ, CMS-FR-NORF, CMS-FR-VETN, CMS-FR-32).

use tauri::Manager;

use super::*;
use crate::documents::{Availability, DocumentsCollection, SourceKind, StoredSource};

/// An app with a project open, and documents beside it in a folder of their
/// own.
struct App {
    app: tauri::App<tauri::test::MockRuntime>,
    _project: tempfile::TempDir,
    docs: tempfile::TempDir,
    store: crate::fs::RootFs,
}

impl App {
    fn new() -> App {
        let project = temp_root();
        let path = crate::changes::canonicalize_lenient(project.path());
        let app = tauri::test::mock_app();
        app.manage(crate::project::ProjectState::default());
        app.manage(crate::global_settings::GlobalSettingsStore::in_memory());
        app.state::<crate::project::ProjectState>().set_root(path);
        let store = app.state::<crate::project::ProjectState>().require_store().unwrap();
        App { app, _project: project, docs: temp_root(), store }
    }

    /// A collection holding the files `names` of the documents folder, each
    /// selected as a file source.
    fn with_collection(self, names: &[&str]) -> App {
        let collection = DocumentsCollection::default();
        collection.open("project", Ok(Vec::new()));
        let sources: Vec<StoredSource> = names
            .iter()
            .map(|name| {
                std::fs::write(self.docs.path().join(name), "text").unwrap();
                StoredSource { kind: SourceKind::File, path: self.path_of(name) }
            })
            .collect();
        collection.add_sources(&sources, &|_, _| Ok(())).unwrap();
        self.app.manage(collection);
        self.refresh();
        self
    }

    fn refresh(&self) {
        let fs = crate::fs::FsAccessState::default();
        self.app.state::<DocumentsCollection>().refresh(
            &fs,
            &crate::documents::log::NullLog,
            &|_| {},
        );
    }

    fn path_of(&self, name: &str) -> String {
        crate::changes::canonicalize_lenient(self.docs.path())
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    fn id_of(&self, name: &str) -> String {
        crate::documents::document_id(&crate::documents::normalise_path(&self.path_of(name)))
    }

    fn open(&self, document_id: &str) -> Result<Discussion, String> {
        crate::comments::open_discussion(
            self.app.handle().clone(),
            DiscussionTarget::Document { document_id: document_id.into() },
            None,
            "body".into(),
            vec![inline_png("a.png", b"\x89PNG")],
            None,
            None,
            None,
            self.app.state(),
            self.app.state::<crate::project::ProjectState>().into(),
        )
    }

    fn list(&self, document_id: &str) -> Result<Vec<Discussion>, String> {
        list_discussions(
            DiscussionTarget::Document { document_id: document_id.into() },
            self.app.state::<crate::project::ProjectState>().into(),
        )
    }

    fn list_all(&self) -> Vec<DiscussionListItem> {
        list_all_discussions(
            self.app.handle().clone(),
            self.app.state::<crate::project::ProjectState>().into(),
        )
        .unwrap()
    }

    /// Whether anything is stored for document owners.
    fn documents_folder_exists(&self) -> bool {
        self.store.path().join("comments/documents").exists()
    }
}

/// The records of the session log whose text matches `query`.
fn logged(query: &str) -> Vec<crate::logging::LogRecord> {
    let filter: crate::logging::LogFilter =
        serde_json::from_value(serde_json::json!({ "query": query })).unwrap();
    crate::logging::BUFFER.query(&filter, None, 5000).expect("a page").records
}

// CMS-FR-GGQZ: `open_discussion` refuses a well-formed id that the collection
// does not hold with `document_not_found`, and stores nothing: no log and no
// attachment.
#[test]
fn open_refuses_a_document_the_collection_does_not_hold() {
    let app = App::new().with_collection(&["a.md"]);
    let absent = "doc-ffffffffffffffffffffffffffffffff";
    assert_eq!(app.open(absent).map(|_| ()), Err(ERR_DOCUMENT_NOT_FOUND.to_string()));
    assert!(!app.documents_folder_exists());
    let refused: Vec<_> =
        logged(absent).into_iter().filter(|r| r.message == "document discussion refused").collect();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].fields.get("documentId"), Some(&serde_json::json!(absent)));
}

// CMS-FR-GGQZ: a document of the collection is opened, available or not.
#[test]
fn open_accepts_a_document_of_the_collection_available_or_not() {
    let app = App::new().with_collection(&["a.md", "b.md"]);
    let (a, b) = (app.id_of("a.md"), app.id_of("b.md"));
    std::fs::remove_file(app.docs.path().join("b.md")).unwrap();
    app.refresh();
    let snapshot = app.app.state::<DocumentsCollection>().snapshot().unwrap();
    let status = |id: &str| snapshot.documents.iter().find(|d| d.id == id).map(|d| d.status);
    assert_eq!(status(&a), Some(Availability::Available));
    assert_eq!(status(&b), Some(Availability::Unavailable));
    for id in [&a, &b] {
        let opened = app.open(id).expect("opened");
        assert_eq!(opened.target, DiscussionTarget::Document { document_id: id.clone() });
        assert!(app
            .store
            .path()
            .join(format!("comments/documents/{id}/discussion.jsonl"))
            .is_file());
    }
}

// CMS-FR-GGQZ: with no collection the open is refused with
// `document_not_found`; with no project it is refused as `no project open`,
// and nothing is stored either way.
#[test]
fn open_without_a_collection_or_a_project_is_refused() {
    let app = App::new();
    let id = "doc-0123456789abcdef0123456789abcdef";
    assert_eq!(app.open(id).map(|_| ()), Err(ERR_DOCUMENT_NOT_FOUND.to_string()));
    assert!(!app.documents_folder_exists());

    let bare = tauri::test::mock_app();
    bare.manage(crate::project::ProjectState::default());
    bare.manage(crate::global_settings::GlobalSettingsStore::in_memory());
    let refused = crate::comments::open_discussion(
        bare.handle().clone(),
        DiscussionTarget::Document { document_id: id.into() },
        None,
        "body".into(),
        Vec::new(),
        None,
        None,
        None,
        bare.state(),
        bare.state::<crate::project::ProjectState>().into(),
    );
    assert_eq!(refused.map(|_| ()), Err("no project open".to_string()));
}

// CMS-FR-NORF: `open_discussion` refuses a malformed id with
// `document_not_found`, stores nothing, and logs the id as `invalid`, never as
// the text it was given.
#[test]
fn open_refuses_a_malformed_id_and_never_logs_it() {
    let app = App::new().with_collection(&["a.md"]);
    let malformed = "../../etc/secret-qzvx";
    assert_eq!(app.open(malformed).map(|_| ()), Err(ERR_DOCUMENT_NOT_FOUND.to_string()));
    assert!(!app.documents_folder_exists());
    assert!(logged("secret-qzvx").is_empty(), "the raw id reached the log");
    let invalid = serde_json::json!("invalid");
    let refused = logged("document discussion refused");
    assert!(
        refused.iter().any(|r| r.message == "document discussion refused"
            && r.fields.get("documentId") == Some(&invalid)),
        "the refusal is logged with the id shown as invalid"
    );
}

// CMS-FR-NORF: the `list_discussions` command refuses a malformed document id
// with `document_not_found` and writes nothing; a well-formed id with no logs
// lists nothing.
#[test]
fn list_discussions_refuses_a_malformed_document_id() {
    let app = App::new();
    for malformed in ["..", "doc-ABC", "doc-0123456789abcdef0123456789abcde/"] {
        assert_eq!(app.list(malformed), Err(ERR_DOCUMENT_NOT_FOUND.to_string()), "{malformed}");
    }
    assert_eq!(app.list("doc-0123456789abcdef0123456789abcdef"), Ok(Vec::new()));
    assert!(!app.documents_folder_exists());
}

// CMS-FR-VETN: the `list_all_discussions` command reads the collection. An
// available document's owner is available; a document that is unavailable, or
// that left the collection, is not, and its discussions are still listed.
#[test]
fn list_all_reads_document_availability_from_the_collection() {
    let app = App::new().with_collection(&["a.md", "b.md", "c.md"]);
    let ids = ["a.md", "b.md", "c.md"].map(|n| app.id_of(n));
    let opened: Vec<Discussion> = ids.iter().map(|id| app.open(id).expect("opened")).collect();
    std::fs::remove_file(app.docs.path().join("b.md")).unwrap();
    app.app
        .state::<DocumentsCollection>()
        .remove_source(&app.path_of("c.md"), &|_, _| Ok(()))
        .unwrap();
    app.refresh();
    let all = app.list_all();
    let unavailable = |thread: &Discussion| {
        all.iter().find(|i| i.discussion.id == thread.id).expect("listed").owner_unavailable
    };
    assert!(!unavailable(&opened[0]), "available");
    assert!(unavailable(&opened[1]), "unavailable");
    assert!(unavailable(&opened[2]), "left the collection");
}

// CMS-FR-32: a list that mixes document owners with artifact and draft owners
// is ordered by `updated_at` descending, the id breaking a tie.
#[test]
fn list_all_orders_document_owners_with_the_others() {
    let dir = temp_root();
    let root = crate::fs::RootFs::for_root(dir.path());
    let open_at = |target: DiscussionTarget, at: &str| {
        open_discussion_unchecked(&root, &target, None, "b".into(), Vec::new(), &human("r"), at)
            .expect("opened")
    };
    let doc = |n: u32| DiscussionTarget::Document { document_id: format!("doc-{n:032x}") };
    let oldest_doc = open_at(doc(1), "2026-01-01T00:00:01Z");
    let artifact =
        open_at(DiscussionTarget::Artifact { artifact_id: "a.md".into() }, "2026-01-01T00:00:02Z");
    let draft = open_at(DiscussionTarget::Draft { draft_id: "d1".into() }, "2026-01-01T00:00:03Z");
    let tied_doc = open_at(doc(2), "2026-01-01T00:00:04Z");
    let tied_artifact =
        open_at(DiscussionTarget::Artifact { artifact_id: "b.md".into() }, "2026-01-01T00:00:04Z");
    let newest_doc = open_at(doc(3), "2026-01-01T00:00:05Z");
    let (tie_first, tie_second) = if tied_doc.id < tied_artifact.id {
        (&tied_doc, &tied_artifact)
    } else {
        (&tied_artifact, &tied_doc)
    };
    let expected: Vec<&str> = [&newest_doc, tie_first, tie_second, &draft, &artifact, &oldest_doc]
        .iter()
        .map(|d| d.id.as_str())
        .collect();
    let all = list_all_discussions_in(&root, &root);
    let listed: Vec<&str> = all.iter().map(|i| i.discussion.id.as_str()).collect();
    assert_eq!(listed, expected);
}
