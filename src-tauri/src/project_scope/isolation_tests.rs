//! Two open projects never share a store (`PWN-project-windows.md`
//! PWN-FR-ISOL, PWN-FR-CTXT).

use super::context;
use super::{ProjectScopes, ProjectStores, Scoped, DEFAULT_SCOPE};
use crate::agent_conversations::TurnRegistry;
use crate::bm25_index::Bm25Indexer;
use crate::project::{OpenProject, ProjectState};
use crate::watcher::ProjectWatcher;
use tauri::test::mock_app;
use tauri::Manager;

fn app_with_two_projects(
) -> (tauri::App<tauri::test::MockRuntime>, tempfile::TempDir, tempfile::TempDir) {
    let app = mock_app();
    app.manage(ProjectScopes::default());
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    {
        let scopes = app.state::<ProjectScopes>();
        scopes.get::<ProjectState>("one").set_root(one.path().to_path_buf());
        scopes.get::<ProjectState>("two").set_root(two.path().to_path_buf());
    }
    (app, one, two)
}

#[project_scope_macros::project_scoped]
fn root_seen_by_a_command(
    project: Scoped<'_, ProjectState>,
    app: tauri::AppHandle<tauri::test::MockRuntime>,
) -> Option<std::path::PathBuf> {
    let _ = &project;
    app.open_project_state().and_then(|state| state.root())
}

#[project_scope_macros::project_scoped]
async fn root_seen_by_an_async_command(
    project: Scoped<'_, ProjectState>,
    app: tauri::AppHandle<tauri::test::MockRuntime>,
) -> Option<std::path::PathBuf> {
    let _ = &project;
    tokio::task::yield_now().await;
    app.open_project_state().and_then(|state| state.root())
}

#[test]
fn a_command_of_each_project_sees_that_project_only() {
    let (app, one, two) = app_with_two_projects();
    let handle = app.handle().clone();
    let scopes = app.state::<ProjectScopes>();
    let first = Scoped::Owned(scopes.get::<ProjectState>("one"), "one".to_string());
    let second = Scoped::Owned(scopes.get::<ProjectState>("two"), "two".to_string());
    assert_eq!(root_seen_by_a_command(first, handle.clone()).as_deref(), Some(one.path()));
    assert_eq!(root_seen_by_a_command(second, handle).as_deref(), Some(two.path()));
}

#[test]
fn an_async_command_of_each_project_sees_that_project_only() {
    let (app, one, two) = app_with_two_projects();
    let handle = app.handle().clone();
    let scopes = app.state::<ProjectScopes>();
    let first = Scoped::Owned(scopes.get::<ProjectState>("one"), "one".to_string());
    let second = Scoped::Owned(scopes.get::<ProjectState>("two"), "two".to_string());
    let (a, b) = tauri::async_runtime::block_on(async {
        tokio::join!(
            root_seen_by_an_async_command(first, handle.clone()),
            root_seen_by_an_async_command(second, handle.clone())
        )
    });
    assert_eq!(a.as_deref(), Some(one.path()));
    assert_eq!(b.as_deref(), Some(two.path()));
}

#[test]
fn code_with_no_context_gets_no_project_while_two_are_open() {
    let (app, _one, _two) = app_with_two_projects();
    assert!(app.handle().open_project_state().is_none());
}

#[test]
fn a_store_of_one_project_does_not_show_in_the_other() {
    let (app, _one, _two) = app_with_two_projects();
    let handle = app.handle();
    let in_one =
        context::run_in("one", || handle.project_store::<TurnRegistry>().shared().unwrap());
    let in_two =
        context::run_in("two", || handle.project_store::<TurnRegistry>().shared().unwrap());
    let again_one =
        context::run_in("one", || handle.project_store::<TurnRegistry>().shared().unwrap());
    assert!(!std::sync::Arc::ptr_eq(&in_one, &in_two));
    assert!(std::sync::Arc::ptr_eq(&in_one, &again_one));
}

// MPR-FR-BCKW: the running turn that a follow-up waits for is found in the store of its
// project, where the application keeps it, and not in another project.
#[test]
fn a_running_turn_is_found_in_the_store_of_its_project() {
    use crate::agent_conversations::{agent_turn_runs, authority_for_test, ConversationOrigin};
    let (app, _one, _two) = app_with_two_projects();
    let handle = app.handle();
    let origin = ConversationOrigin {
        discussion_id: "d1".into(),
        target: crate::comments::DiscussionTarget::Map,
        fragment_target: None,
    };
    context::run_in("one", || {
        authority_for_test::register_turn(handle, origin, None, None);
    });
    let nickname = crate::agents::Agent::default().nickname;
    assert!(context::run_in("one", || agent_turn_runs(handle, "d1", &nickname)));
    assert!(!context::run_in("two", || agent_turn_runs(handle, "d1", &nickname)));
}

#[test]
fn every_project_store_is_separate_per_project() {
    let (app, _one, _two) = app_with_two_projects();
    let handle = app.handle();
    let watcher_one =
        context::run_in("one", || handle.project_store::<ProjectWatcher>().shared().unwrap());
    let watcher_two =
        context::run_in("two", || handle.project_store::<ProjectWatcher>().shared().unwrap());
    assert!(!std::sync::Arc::ptr_eq(&watcher_one, &watcher_two));
    let index_one =
        context::run_in("one", || handle.project_store::<Bm25Indexer>().shared().unwrap());
    let index_two =
        context::run_in("two", || handle.project_store::<Bm25Indexer>().shared().unwrap());
    assert!(!std::sync::Arc::ptr_eq(&index_one, &index_two));
}

#[test]
fn a_thread_started_in_a_project_reads_the_stores_of_that_project() {
    let (app, _one, _two) = app_with_two_projects();
    let handle = app.handle().clone();
    let expected =
        context::run_in("two", || handle.project_store::<TurnRegistry>().shared().unwrap());
    let from_thread = context::run_in("two", || {
        let handle = handle.clone();
        context::thread_spawn(move || handle.project_store::<TurnRegistry>().shared().unwrap())
            .join()
            .unwrap()
    });
    assert!(std::sync::Arc::ptr_eq(&expected, &from_thread));
}

#[test]
fn code_with_no_context_and_one_open_project_gets_that_project() {
    let app = mock_app();
    app.manage(ProjectScopes::default());
    let dir = tempfile::tempdir().unwrap();
    app.state::<ProjectScopes>().get::<ProjectState>("only").set_root(dir.path().to_path_buf());
    let handle = app.handle();
    let sole = handle.project_store::<TurnRegistry>().shared().unwrap();
    let named =
        context::run_in("only", || handle.project_store::<TurnRegistry>().shared().unwrap());
    assert!(std::sync::Arc::ptr_eq(&sole, &named));
}

// PWN-FR-CTXT, PWN-FR-UHLU: the context of the default scope is a context.
// Code in it gets no open project, also when exactly one project is open.
#[test]
fn the_default_scope_context_gets_no_open_project() {
    let app = mock_app();
    app.manage(ProjectScopes::default());
    let dir = tempfile::tempdir().unwrap();
    app.state::<ProjectScopes>().get::<ProjectState>("only").set_root(dir.path().to_path_buf());
    let handle = app.handle();
    assert!(handle.open_project_state().is_some(), "no context finds the one open project");
    context::run_in(DEFAULT_SCOPE, || assert!(handle.open_project_state().is_none()));
    context::run_in("only", || assert!(handle.open_project_state().is_some()));
}

#[test]
fn no_context_and_two_open_projects_use_the_default_scope() {
    let (app, _one, _two) = app_with_two_projects();
    let handle = app.handle();
    let none = handle.project_store::<TurnRegistry>().shared().unwrap();
    let default_scope = app.state::<ProjectScopes>().get::<TurnRegistry>(DEFAULT_SCOPE);
    assert!(std::sync::Arc::ptr_eq(&none, &default_scope));
}

fn close(app: &tauri::App<tauri::test::MockRuntime>, id: &str) {
    let scopes = app.state::<ProjectScopes>();
    crate::project::close_project(
        app.handle().clone(),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
        Scoped::Owned(scopes.get(id), id.to_string()),
    );
}

// LGC-FR-15: the diagnostic buffer serves every open project. Closing one of
// two projects keeps the records of the other, and the close of the last
// project clears it.
#[test]
fn closing_one_of_two_projects_keeps_the_log_of_the_other() {
    use crate::logging::BUFFER;
    let (app, _one, _two) = app_with_two_projects();
    let before = BUFFER.state().generation;

    context::run_in("one", || close(&app, "one"));
    assert_eq!(BUFFER.state().generation, before, "the project two is still open");

    context::run_in("two", || close(&app, "two"));
    assert_eq!(BUFFER.state().generation, before + 1, "the last close clears the buffer");
}

// FSA-FR-21, FSA-FR-29, FSA-FR-TSHC, PWN-FR-ISOL: the close of one project
// discards the filesystem instances of that project and keeps every instance of
// the other open project.
#[test]
fn closing_one_of_two_projects_keeps_the_filesystem_instances_of_the_other() {
    use crate::fs::FsAccessState;
    let (app, one, two) = app_with_two_projects();
    let scopes = app.state::<ProjectScopes>();
    for (id, dir) in [("one", &one), ("two", &two)] {
        let fs = scopes.get::<FsAccessState>(id);
        fs.install_for_worktree(dir.path()).unwrap();
        fs.open_agent_session(&format!("turn-{id}")).unwrap();
    }
    let kept = scopes.get::<FsAccessState>("one").get().unwrap();

    context::run_in("two", || close(&app, "two"));

    let closed = scopes.get::<FsAccessState>("two");
    assert!(closed.get().is_none());
    assert_eq!(closed.agent_session_count(), 0);
    let open = scopes.get::<FsAccessState>("one");
    assert!(std::sync::Arc::ptr_eq(&kept, &open.get().unwrap()));
    assert!(open.agent_session("turn-one").is_some());
}

// PWN-FR-UHLU, PST-FR-14: a close that names a project tears down that project
// alone. The call runs with no outer context, so the command sets the context
// itself.
#[test]
fn a_named_close_tears_down_that_project_alone() {
    use crate::documents::DocumentsCollection;
    use crate::fs::FsAccessState;
    let (app, one, two) = app_with_two_projects();
    let scopes = app.state::<ProjectScopes>();
    for (id, dir) in [("one", &one), ("two", &two)] {
        let fs = scopes.get::<FsAccessState>(id);
        fs.install_for_worktree(dir.path()).unwrap();
        let root = crate::fs::RootFs::new(dir.path().to_path_buf(), fs.get().unwrap());
        scopes.get::<Bm25Indexer>(id).mount(&root);
        scopes.get::<DocumentsCollection>(id).open(id, Ok(Vec::new()));
    }

    close(&app, "two");

    assert!(scopes.get::<ProjectState>("two").root().is_none());
    assert!(scopes.get::<Bm25Indexer>("two").root().is_none());
    assert!(!scopes.get::<DocumentsCollection>("two").is_open());
    assert!(scopes.get::<FsAccessState>("two").get().is_none());
    assert_eq!(scopes.get::<ProjectState>("one").root().as_deref(), Some(one.path()));
    assert_eq!(scopes.get::<Bm25Indexer>("one").root().as_deref(), Some(one.path()));
    assert!(scopes.get::<DocumentsCollection>("one").is_open());
    assert!(scopes.get::<FsAccessState>("one").get().is_some());
}

// PWN-FR-UHLU, FSA-FR-TSHC, FSA-FR-ZZNJ: a close that names no project runs
// its teardown in the default scope. The one open project keeps its root, its
// indexes, its Documents collection, and its filesystem instances.
#[test]
fn a_close_with_no_project_id_closes_no_open_project() {
    use crate::documents::DocumentsCollection;
    use crate::fs::FsAccessState;
    let app = mock_app();
    app.manage(ProjectScopes::default());
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let scopes = app.state::<ProjectScopes>();
    let fs = scopes.get::<FsAccessState>("only");
    fs.install_for_worktree(&root).unwrap();
    fs.open_agent_session("turn-only").unwrap();
    let kept = fs.get().unwrap();
    scopes.get::<ProjectState>("only").set_root_with_access(root.clone(), Some(kept.clone()));
    scopes.get::<Bm25Indexer>("only").mount(&crate::fs::RootFs::new(root.clone(), kept.clone()));
    scopes.get::<DocumentsCollection>("only").open("only", Ok(Vec::new()));

    close(&app, DEFAULT_SCOPE);

    assert_eq!(scopes.get::<ProjectState>("only").root().as_deref(), Some(root.as_path()));
    assert_eq!(scopes.get::<Bm25Indexer>("only").root().as_deref(), Some(root.as_path()));
    assert!(scopes.get::<DocumentsCollection>("only").is_open());
    let open = scopes.get::<FsAccessState>("only");
    assert!(std::sync::Arc::ptr_eq(&kept, &open.get().unwrap()));
    assert!(open.agent_session("turn-only").is_some());
}

mod events_to_windows {
    use super::*;
    use crate::progress::{self, ProgressRegistry, OPERATION_PROGRESS};
    use crate::project_windows::{ProjectWindowEntry, ProjectWindows};
    use std::sync::{Arc, Mutex};
    use tauri::{Listener, WebviewUrl, WebviewWindowBuilder};

    fn entry(id: &str, label: &str) -> ProjectWindowEntry {
        ProjectWindowEntry {
            project_id: id.to_string(),
            name: id.to_string(),
            window_label: label.to_string(),
            needs_attention: false,
        }
    }

    type Seen = Arc<Mutex<Vec<serde_json::Value>>>;

    fn listen_in(app: &tauri::App<tauri::test::MockRuntime>, label: &str) -> Seen {
        listen_for(app, label, OPERATION_PROGRESS)
    }

    fn listen_for(app: &tauri::App<tauri::test::MockRuntime>, label: &str, event: &str) -> Seen {
        let window = WebviewWindowBuilder::new(app, label, WebviewUrl::default()).build().unwrap();
        let seen: Seen = Arc::default();
        let sink = seen.clone();
        window.listen(event, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or_default();
            sink.lock().unwrap().push(payload);
        });
        seen
    }

    #[test]
    fn the_progress_of_a_project_reaches_the_window_of_that_project_only() {
        let (app, _one, _two) = app_with_two_projects();
        let windows = ProjectWindows::default();
        windows.lock().open(entry("one", "main"));
        windows.lock().open(entry("two", "project-1"));
        app.manage(windows);
        let in_one = listen_in(&app, "main");
        let in_two = listen_in(&app, "project-1");
        let handle = app.handle().clone();

        for id in ["one", "two"] {
            context::run_in(id, || {
                let registry = handle.project_store::<ProgressRegistry>();
                progress::register_and_publish(&handle, &registry, "scan", id, None, None);
            });
        }

        let one = in_one.lock().unwrap();
        let two = in_two.lock().unwrap();
        assert_eq!(one.len(), 1, "the window of the project one gets one event");
        assert_eq!(two.len(), 1, "the window of the project two gets one event");
        assert_eq!(one[0]["projectId"], "one");
        assert_eq!(one[0]["label"], "one");
        assert_eq!(two[0]["projectId"], "two");
        assert_eq!(two[0]["label"], "two");
    }

    #[test]
    fn a_statistics_append_queued_from_a_project_reaches_the_window_of_that_project_only() {
        use crate::change_statistics::{record_change_statistics_event, CHANGE_STATISTICS_CHANGED};
        use crate::statistics::{wait_for_writer, EventBody};

        let (app, _one, _two) = app_with_two_projects();
        let windows = ProjectWindows::default();
        windows.lock().open(entry("one", "main"));
        windows.lock().open(entry("two", "project-1"));
        app.manage(windows);
        let in_one = listen_for(&app, "main", CHANGE_STATISTICS_CHANGED);
        let in_two = listen_for(&app, "project-1", CHANGE_STATISTICS_CHANGED);
        let handle = app.handle().clone();

        context::run_in("two", || {
            record_change_statistics_event(
                &handle,
                "stream-1",
                "change-1",
                EventBody::EditingInterval {
                    interval_id: "i1".to_string(),
                    started_at: "2026-03-14T12:00:00.000Z".to_string(),
                    ended_at: "2026-03-14T12:01:00.000Z".to_string(),
                },
            );
        });
        wait_for_writer();

        assert!(in_one.lock().unwrap().is_empty(), "the window of the project one gets nothing");
        let two = in_two.lock().unwrap();
        assert_eq!(two.len(), 1, "the window of the project two gets one event");
        assert_eq!(two[0]["projectId"], "two");
        assert_eq!(two[0]["streamId"], "stream-1");
    }
}
