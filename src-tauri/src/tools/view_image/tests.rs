//! Tests for `VIM-view-image-tool.md`. How the image gets into the exchange is
//! in `agent_conversations/tests/document_images.rs`.

use rig::tool::PortableTool;

use super::*;
use crate::document_images::tests::{data_uri, png};
use crate::documents::SourceKind;
use crate::tools::tests::document_fixture::DocFixture;
use crate::tools::tests::{agent_session, block_on};

struct World {
    docs: DocFixture,
    session: String,
    turn: Arc<TurnImages>,
}

impl World {
    fn new() -> Self {
        let docs = DocFixture::new();

        let app = &docs.fixture.app;
        let root = tauri::Manager::state::<crate::bm25_index::Bm25Indexer>(app).root().unwrap();
        let session = agent_session(app, &root, "view-image");
        let turn = Arc::new(TurnImages::default());
        turn.set_accepts(true);
        World { docs, session, turn }
    }

    fn root(&self) -> std::path::PathBuf {
        tauri::Manager::state::<crate::bm25_index::Bm25Indexer>(&self.docs.fixture.app)
            .root()
            .unwrap()
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.root().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn view(&self, document: &str, image: &str) -> Result<ViewImageOutput, ToolRefusal> {
        let tool = ViewImageTool::new(
            self.docs.fixture.handle(),
            self.session.clone(),
            vec!["docs/guide.md".to_string()],
            Arc::clone(&self.turn),
        );
        block_on(tool.call(ViewImageArgs { document: document.into(), image: image.into() }))
    }
}

fn code(outcome: Result<ViewImageOutput, ToolRefusal>) -> (String, bool) {
    let refusal = outcome.expect_err("a refusal");
    (refusal.reason().to_string(), refusal.retryable())
}

// VIM-FR-DAQZ, VIM-FR-AZWK, VIM-FR-HVMI, VIM-FR-BOWR: the image goes to the
// turn, through a file, and each refusal says what to do.
#[test]
fn an_image_that_a_readable_file_refers_to_is_shown() {
    let w = World::new();
    let (uri, encoded) = data_uri("e");
    w.write("docs/img/a.png", &png("a"));
    w.write("docs/unnamed.png", &png("u"));
    let text = format!("![Login](./img/a.png)\n![]({uri})\n![w](https://example.com/w.png)\n");
    w.write("docs/guide.md", text.as_bytes());
    w.write("src/main.rs", b"// ![x](../docs/img/a.png)");

    let shown = w.view("docs/guide.md", "img/a.png").expect("shown");
    assert_eq!((shown.shown, shown.media_type.as_str(), shown.bytes), (true, "image/png", 9));
    let id = crate::document_images::reduce(&text).embedded.into_keys().next().unwrap();
    w.view(" docs/guide.md ", &format!("image-{id}")).expect("the embedded image");
    let waiting = w.turn.take();
    assert_eq!(waiting.len(), 2);
    assert_eq!(waiting[0].context, "[view_image: ./img/a.png \"Login\" of docs/guide.md]");
    assert_eq!(waiting[1].data, encoded);
    assert!(w.turn.take().is_empty(), "each image goes out one time");

    for (document, image, expected) in [
        ("", "img/a.png", ("blank_argument", true)),
        ("docs/guide.md", " ", ("blank_argument", true)),
        // A file of the project that the document does not name.
        ("docs/guide.md", "unnamed.png", ("image_not_in_document", true)),
        ("docs/guide.md", "https://example.com/w.png", ("image_outside_project", false)),
        ("src/main.rs", "../docs/img/a.png", ("not_an_artifact", true)),
    ] {
        let (got, retryable) = code(w.view(document, image));
        assert_eq!((got.as_str(), retryable), expected, "{document} {image}");
    }
    assert!(w.turn.take().is_empty(), "a refusal shows nothing");
}

// VIM-FR-JJOB, VIM-FR-FSWQ.
#[test]
fn a_turn_shows_ten_images_and_a_text_model_none() {
    let w = World::new();
    w.write("docs/a.png", &png("a"));
    w.write("docs/guide.md", b"![a](a.png)");
    w.turn.set_accepts(false);
    assert_eq!(code(w.view("docs/guide.md", "a.png")), ("no_image_input".to_string(), false));
    w.turn.set_accepts(true);
    for _ in 0..TURN_IMAGES {
        w.view("docs/guide.md", "a.png").expect("under the limit");
        w.turn.take();
    }
    assert_eq!(code(w.view("docs/guide.md", "a.png")), ("image_limit".to_string(), false));
}

// VIM-FR-DAQZ, GDT-FR-ZGBZ: a reference document outside the project shows its
// embedded image and no file beside it.
#[test]
fn a_reference_document_is_named_by_its_id() {
    let w = World::new();
    let (uri, encoded) = data_uri("d");
    w.docs.write("refs/a.png", "\u{89}PNG");
    w.docs.write("refs/doc.md", &format!("![a](a.png)\n![b]({uri})\n"));
    w.docs.select(SourceKind::Folder, "refs");
    let id = w.docs.id_of("refs/doc.md");
    assert_eq!(code(w.view(&id, "a.png")), ("image_outside_project".to_string(), false));
    let embedded = crate::document_images::reduce(&uri).embedded.into_keys().next().unwrap();
    w.view(&id, &embedded).expect("the embedded image");
    assert_eq!(w.turn.take()[0].data, encoded);
    let unknown = format!("doc-{}", "0".repeat(32));
    assert_eq!(w.view(&unknown, "a.png").unwrap_err(), ToolRefusal::DocumentNotFound);
}

// VIM-FR-DAQZ, VIM-FR-HVMI: a task shows its own image, and no file of the project.
#[test]
fn a_task_is_named_by_its_id() {
    let w = World::new();
    w.write("docs/a.png", &png("p"));
    let root = crate::tools::require_stored_root(&w.docs.fixture.handle(), &w.session).unwrap();
    let created = crate::tasks::create_task_at_root(&root, Some("pictures")).unwrap();
    let id = created.task.id.clone();
    let encoded = base64::engine::general_purpose::STANDARD.encode(png("t"));
    let stored = crate::task_assets::store_image_impl(
        &root,
        &id,
        "image/png",
        None,
        &encoded,
        &|_: &str| {},
    )
    .unwrap();
    let body = format!("![T]({})\n![P](docs/a.png)\n", stored.reference);
    crate::tasks::save_task_file_impl(&root, &id, &created.file, &body).unwrap();
    w.view(&id, &stored.reference).expect("the image of the task");
    assert_eq!(w.turn.take()[0].data, encoded);
    assert_eq!(code(w.view(&id, "docs/a.png")), ("image_outside_project".to_string(), false));
}

// VIM-FR-QCRX: a record names the type and the size, or the reason, and nothing of
// the document.
#[test]
fn a_record_holds_no_name_of_the_document_or_the_image() {
    use crate::logging::{LogFilter, LogLevel};
    static VIEWED: LogBuffer = LogBuffer::new();
    let w = World::new();
    w.write("docs/hidden-name.png", &png("a"));
    w.write("docs/guide.md", b"![Private words](hidden-name.png)");
    for image in ["hidden-name.png", "other-name.png"] {
        let tool = ViewImageTool::new(
            w.docs.fixture.handle(),
            w.session.clone(),
            vec!["docs/guide.md".to_string()],
            Arc::clone(&w.turn),
        )
        .with_buffer(&VIEWED);
        let args = ViewImageArgs { document: "docs/guide.md".into(), image: image.into() };
        let _ = block_on(tool.call(args));
    }
    let filter = LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() };
    let records = VIEWED.query(&filter, None, 10).unwrap().records;
    assert_eq!(records.len(), 2);
    let text = serde_json::to_string(&records).unwrap();
    assert!(text.contains("image/png") && text.contains("image_not_in_document"), "{text}");
    for hidden in ["guide", "name.png", "Private"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
}
