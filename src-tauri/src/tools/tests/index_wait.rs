//! The wait of a search for the first build of its index (TLC-FR-VAZY, BMI-FR-XJZR). The
//! clock of each test stands still and moves on only while a call waits.

use super::*;
use crate::bm25_index::IndexId;
use crate::fs::RootFs;

/// A project with one skill and one specification that was just opened: no pass ran.
fn just_opened() -> (tauri::App<tauri::test::MockRuntime>, TempDir) {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("specifications")).unwrap();
    std::fs::write(dir.path().join("specifications/a.md"), "# Relay\n\nteardown\n").unwrap();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let app = mock_app();
    app.state::<Bm25Indexer>().mount(&RootFs::for_root(&root));
    (app, dir)
}

async fn search(app: &tauri::App<tauri::test::MockRuntime>) -> Result<usize, ToolRefusal> {
    let args = spec_search::SpecificationSearchArgs { query: "teardown".into(), limit: None };
    let output = SpecSearchTool::new(app.handle().clone()).call(args).await?;
    Ok(output.specifications.len())
}

// TLC-FR-VAZY, SPS-FR-16: a search that comes during the first build waits for it, and then
// it finds what is there.
#[tokio::test(start_paused = true)]
async fn a_search_waits_for_the_first_build() {
    let (app, _dir) = just_opened();
    let indexer = app.state::<Bm25Indexer>();
    assert!(!indexer.is_ready(IndexId::Spec));
    indexer.schedule_for_test();
    let build = async {
        tokio::time::sleep(std::time::Duration::from_secs(9)).await;
        let root = indexer.root_fs().expect("a root");
        indexer.run_pass(app.handle(), &root, PassScope::ALL, indexer.generation());
    };
    let (found, ()) = tokio::join!(search(&app), build);
    assert_eq!(found, Ok(1));
    assert!(indexer.is_ready(IndexId::Skills) && indexer.is_ready(IndexId::Tasks));
}

// TLC-FR-VAZY: where the build does not end in time, or does not run at all, the call is a
// retryable refusal and no empty answer.
#[tokio::test(start_paused = true)]
async fn a_search_with_no_index_does_not_say_that_nothing_exists() {
    let (app, _dir) = just_opened();
    let started = tokio::time::Instant::now();
    assert_eq!(search(&app).await, Err(INDEX_NOT_READY));
    // DST-FR-18, NST-FR-17, SST-FR-14
    let (handle, query) = (app.handle().clone(), || "teardown".to_string());
    let tasks = task_search::TaskSearchArgs { query: query(), limit: None };
    let tasks = task_search::TaskSearchTool::new(handle.clone(), "s").call(tasks).await;
    assert_eq!(tasks.unwrap_err(), INDEX_NOT_READY);
    let notes = note_search::NoteSearchArgs { query: query(), limit: None };
    let notes = note_search::NoteSearchTool::new(handle.clone(), "s").call(notes).await;
    assert_eq!(notes.unwrap_err(), INDEX_NOT_READY);
    let skills = skill_search::SkillSearchArgs { query: query(), limit: None };
    let filter = crate::skills::SkillFilter::all_project();
    let skills = skill_search::SkillSearchTool::new(handle, filter).call(skills).await;
    assert_eq!(skills.unwrap_err(), INDEX_NOT_READY);
    assert_eq!(started.elapsed(), std::time::Duration::ZERO, "no pass is coming");
    app.state::<Bm25Indexer>().schedule_for_test();
    assert_eq!(search(&app).await, Err(INDEX_NOT_READY));
    assert_eq!(started.elapsed(), std::time::Duration::from_secs(20));
    assert!(INDEX_NOT_READY.retryable());
    assert_eq!(INDEX_NOT_READY.kind(), ToolErrorKind::Other);
}

// SDT-FR-AMNB, BMI-FR-XJZR: a search of the documents waits until the collection was read and
// indexed. A collection that was read and holds nothing gives an empty answer at once.
#[tokio::test(start_paused = true)]
async fn a_search_of_documents_waits_for_the_first_refresh() {
    let fixture = super::document_fixture::DocFixture::new();
    fixture.write("refs/a.md", "# Manatee\n\nIt grazes.\n");
    let search = || async {
        let args = document_search::SearchDocumentsArgs { query: "manatee".into(), limit: None };
        let tool = document_search::SearchDocumentsTool::new(fixture.fixture.handle());
        tool.call(args).await.map(|output| output.documents.len())
    };
    let read = async {
        tokio::time::sleep(std::time::Duration::from_secs(9)).await;
        fixture.select(crate::documents::SourceKind::Folder, "refs");
    };
    let (found, ()) = tokio::join!(search(), read);
    assert_eq!(found, Ok(1));

    let empty = super::document_fixture::DocFixture::new();
    let fs = empty.fixture.app.state::<crate::fs::FsAccessState>();
    empty.collection().refresh(&fs, &empty.fixture.handle(), &|_| {});
    let ready = wait_for_index(&empty.fixture.handle(), IndexId::Documents).await;
    assert_eq!(ready, Ok(()), "no pass read the collection after its refresh");
}

// BMI-FR-XJZR: a new content root makes each index not ready again, and a pass over one part
// makes only that part ready.
#[test]
fn an_index_is_ready_after_a_pass_that_covered_it() {
    let (app, dir) = just_opened();
    let indexer = app.state::<Bm25Indexer>();
    let root = RootFs::for_root(crate::changes::canonicalize_lenient(dir.path()));
    indexer.run_pass(app.handle(), &root, PassScope::TASKS, indexer.generation());
    assert!(indexer.is_ready(IndexId::Tasks) && !indexer.is_ready(IndexId::Spec));
    indexer.run_pass(app.handle(), &root, PassScope::ALL, indexer.generation());
    assert!(indexer.is_ready(IndexId::Spec));
    assert!(!indexer.is_ready(IndexId::Documents), "no collection was read");
    indexer.mount(&root);
    assert!(!indexer.is_ready(IndexId::Tasks));
}
