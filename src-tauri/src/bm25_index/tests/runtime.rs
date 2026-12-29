//! Mounted state and end-to-end passes over a real tree.

use super::*;

// ---------------------------------------------------------------------------
// Mounted state: teardown, and the task channel (BMI-FR-13, BMI-FR-14 / BMI-FR-25 / DRS-FR-28, DRS-FR-20)
// ---------------------------------------------------------------------------

#[test]
fn a_query_against_an_unmounted_indexer_returns_an_empty_list() {
    // BMI-FR-10: no project open is an empty list, not an error.
    let indexer = Bm25Indexer::default();
    assert!(search(&indexer, &[], "anything", 10).is_empty());
    assert_eq!(indexer.root(), None);
}

#[test]
fn mounting_a_root_discards_what_the_previous_root_left() {
    // BMI-FR-25: nothing from the outgoing root is carried over or merged.
    let indexer = Bm25Indexer::default();
    indexer.mount(&scratch_root("a"));
    indexer.publish(pass(
        &IndexSet::default(),
        vec![artifact(IndexId::Spec, "a.md", "teardown")],
        PassScope::ALL,
    ));
    assert!(!search(&indexer, &[], "teardown", 10).is_empty());

    let b = scratch_root("b");
    indexer.mount(&b);
    assert!(search(&indexer, &[], "teardown", 10).is_empty(), "the new root starts from nothing");
    assert_eq!(indexer.root().unwrap(), b.path());
}

#[test]
fn clearing_discards_every_index_and_stops_scheduling_passes() {
    // BMI-FR-25: a query after the close returns an empty list.
    let indexer = Bm25Indexer::default();
    indexer.mount(&scratch_root("a"));
    indexer.publish(pass(
        &IndexSet::default(),
        vec![artifact(IndexId::Spec, "a.md", "teardown")],
        PassScope::ALL,
    ));

    indexer.clear();
    assert!(search(&indexer, &[], "teardown", 10).is_empty());
    assert_eq!(indexer.root(), None);
}

#[test]
fn requesting_a_pass_with_nothing_mounted_does_nothing() {
    // A pass would have no root to reconcile against, and the request must not
    // spawn a thread that spins on one.
    let app = mounted_app();
    request_pass(&app.handle().clone(), PassScope::ALL);
    assert!(!app.state::<Bm25Indexer>().schedule().scheduled);
}

/// Mount `name` and drain the build that the mount asks for, so that a test
/// starts from a scheduler with nothing pending.
fn idle_scheduler(name: &str) -> (Bm25Indexer, crate::fs::RootFs) {
    use crate::bm25_index::scheduling::{enqueue, finish_pass, take_pass};
    let indexer = Bm25Indexer::default();
    let root = scratch_root(name);
    indexer.mount(&root);
    assert!(enqueue(&indexer, PassScope::ALL));
    assert_eq!(take_pass(&indexer).map(|(_, scope)| scope), Some(PassScope::ALL));
    assert!(!finish_pass(&indexer));
    (indexer, root)
}

// BMI-FR-21: a burst of requests on a mounted root starts one pass thread, and
// that thread runs one pass that covers the scope of every request of the
// burst. The thread body runs here with a wait that sends the rest of the
// burst, so no test waits out the real window.
#[test]
fn a_burst_of_requests_collapses_into_one_pass() {
    use crate::bm25_index::scheduling::{enqueue, run_scheduled};
    let (indexer, root) = idle_scheduler("burst");
    assert!(enqueue(&indexer, PassScope::ARTIFACTS), "the first request starts the thread");

    let mut waits = 0;
    let mut passes: Vec<(std::path::PathBuf, PassScope)> = Vec::new();
    run_scheduled(
        &indexer,
        || {
            waits += 1;
            if waits == 1 {
                assert!(!enqueue(&indexer, PassScope::TASKS), "a later request starts no thread");
                assert!(!enqueue(&indexer, PassScope::NOTES));
                assert!(!enqueue(&indexer, PassScope::ARTIFACTS));
            }
        },
        |pass_root, scope| passes.push((pass_root.to_path_buf(), scope)),
    );

    assert_eq!(
        passes,
        [(
            root.to_path_buf(),
            PassScope { artifacts: true, tasks: true, notes: true, documents: false }
        )],
        "one pass covers every request of the burst"
    );
    assert!(!indexer.schedule().scheduled, "the thread ended");
}

// BMI-FR-21: a request that arrives while a pass runs is served by one more
// pass of the same thread, which covers that request only.
#[test]
fn a_request_during_a_pass_is_served_by_one_more_pass() {
    use crate::bm25_index::scheduling::{enqueue, run_scheduled};
    let (indexer, _root) = idle_scheduler("during");
    assert!(enqueue(&indexer, PassScope::ARTIFACTS));

    let mut passes: Vec<PassScope> = Vec::new();
    run_scheduled(
        &indexer,
        || {},
        |_, scope| {
            if passes.is_empty() {
                assert!(!enqueue(&indexer, PassScope::DOCUMENTS), "the running thread takes it in");
                assert!(!enqueue(&indexer, PassScope::DOCUMENTS));
            }
            passes.push(scope);
        },
    );

    assert_eq!(passes, [PassScope::ARTIFACTS, PassScope::DOCUMENTS]);
    assert!(!indexer.schedule().scheduled);
}

// BMI-FR-21, BMI-FR-25: a project switch closes and mounts inside the window of
// a thread that is alive. The request of the new mount starts no second thread,
// and the one thread runs one pass of the new root only.
#[test]
fn a_new_mount_inside_the_window_is_served_by_the_thread_that_is_alive() {
    use crate::bm25_index::scheduling::{enqueue, run_scheduled};
    let (indexer, _old) = idle_scheduler("switch-old");
    assert!(enqueue(&indexer, PassScope::TASKS));
    let new_root = scratch_root("switch-new");

    let mut waits = 0;
    let mut passes: Vec<(std::path::PathBuf, PassScope)> = Vec::new();
    run_scheduled(
        &indexer,
        || {
            waits += 1;
            if waits == 1 {
                indexer.clear();
                indexer.mount(&new_root);
                assert!(!enqueue(&indexer, PassScope::ALL), "the thread that is alive takes it in");
            }
        },
        |pass_root, scope| passes.push((pass_root.to_path_buf(), scope)),
    );

    assert_eq!(passes, [(new_root.to_path_buf(), PassScope::ALL)]);
    assert!(!indexer.schedule().scheduled);
}

// BMI-FR-21, BMI-FR-25: a close during a pass, with a request pending, ends the
// thread after that pass. No pass runs against the closed root.
#[test]
fn a_close_during_a_pass_ends_the_thread_after_it() {
    use crate::bm25_index::scheduling::{enqueue, run_scheduled};
    let (indexer, _root) = idle_scheduler("close-during");
    assert!(enqueue(&indexer, PassScope::ARTIFACTS));

    let mut passes = 0;
    run_scheduled(
        &indexer,
        || {},
        |_, _| {
            passes += 1;
            assert!(!enqueue(&indexer, PassScope::DOCUMENTS));
            indexer.clear();
        },
    );

    assert_eq!(passes, 1);
    assert!(!indexer.schedule().scheduled);
}

// BMI-FR-21, BMI-FR-25: a close during the window ends the thread with no
// pass, and a later request on a new mount starts a new thread.
#[test]
fn a_close_during_the_window_ends_the_thread_with_no_pass() {
    use crate::bm25_index::scheduling::{enqueue, take_pass};
    let indexer = Bm25Indexer::default();
    indexer.mount(&scratch_root("close"));
    assert!(enqueue(&indexer, PassScope::ARTIFACTS));
    indexer.clear();
    assert!(take_pass(&indexer).is_none());
    assert!(!indexer.schedule().scheduled);
    assert!(!enqueue(&indexer, PassScope::ARTIFACTS), "nothing is mounted");

    indexer.mount(&scratch_root("close-again"));
    assert!(enqueue(&indexer, PassScope::ARTIFACTS), "a new mount starts a new thread");
}

#[test]
fn a_task_change_is_recorded_on_the_internal_channel_and_dirties_the_tasks_scope() {
    // DRS-FR-28 / BMI-FR-19. The channel is internal by construction, so what
    // a consumer received is its only observable.
    // Deliberately unmounted: `request_pass` returns before spawning, so this
    // test asserts on the channel alone and leaves no pass thread to wake up
    // 250ms later against a `TempDir` that has already been removed.
    let app = mounted_app();
    let handle = app.handle().clone();

    let change =
        crate::tasks::TaskChange { task_id: "d1".to_string(), paths: vec!["spec.md".to_string()] };
    note_task_change(&handle, &change);

    let indexer = app.state::<Bm25Indexer>();
    assert_eq!(indexer.take_task_changes(), vec![change.clone()]);
    assert_eq!(
        scope_for_task_change(&change),
        PassScope::TASKS,
        "a task change dirties the tasks half and only that half"
    );
}

#[test]
fn no_task_change_ever_dirties_the_artifact_half() {
    // BMI-FR-20: a graduation writes into the project through its own targeted
    // operation and leaves the task where it is, so this channel carries
    // nothing about the project tree and there is no shape of task change that
    // widens the scope. The published files arrive on the watcher's report of
    // those paths, like every other project write.
    for paths in [
        Vec::new(),
        vec!["spec.md".to_string()],
        vec!["ui/a.md".to_string(), "ui/b.md".to_string()],
    ] {
        let change = crate::tasks::TaskChange { task_id: "d1".to_string(), paths };
        assert_eq!(scope_for_task_change(&change), PassScope::TASKS);
    }
}

// ---------------------------------------------------------------------------
// End to end over a real tree (BMI-FR-12, BMI-FR-13 / BMI-FR-18, BMI-FR-21, BMI-FR-22 / BMI-FR-19 / BMI-FR-26)
// ---------------------------------------------------------------------------

/// A project whose files the scan classifies, so a pass has something real to
/// reconcile against.
fn project_with_artifacts() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(root.join("specifications")).unwrap();
    std::fs::create_dir_all(root.join(".claude/skills")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("specifications/wtc.md"),
        // Carries the query term the pass tests search for, so a hit here is
        // evidence the file was indexed rather than evidence about its wording.
        "# Worktree context\n\nActivating a worktree runs the teardown of the scan.\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".claude/skills/review.md"),
        "# Review\n\nReview the diff for teardown bugs.\n",
    )
    .unwrap();
    // Carries no artifact type, so it must reach no index (BMI-FR-03).
    std::fs::write(root.join("src/main.rs"), "// teardown happens here\n").unwrap();
    dir
}

#[test]
fn a_pass_over_a_real_tree_indexes_the_typed_files_and_nothing_else() {
    // BMI-FR-03 / BMI-FR-13 / BMI-FR-22 / BMI-FR-26.
    let dir = project_with_artifacts();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));

    // The generation is read into a binding first, deliberately: inlining
    // `indexer.generation()` into the call would keep that guard alive
    // across it, and `run_pass` locks the same non-reentrant mutex.
    let generation = indexer.generation();
    let stats = indexer
        .run_pass(&handle, &crate::fs::RootFs::for_root(&root), PassScope::ALL, generation)
        .expect("the pass publishes");
    // DSL-FR-ZUFC: the built-in skills' descriptors were indexed at mount, so
    // this pass finds them unchanged and indexes the project's files alone.
    assert_eq!(stats.files_indexed, 2, "the spec and the skill, not main.rs");

    let snapshot = indexer.snapshot();
    assert_eq!(snapshot.paths(IndexId::Spec), vec!["specifications/wtc.md".to_string()]);
    assert_eq!(snapshot.paths(IndexId::Skill), vec![".claude/skills/review.md".to_string()]);

    let hits = search(&indexer, &[], "teardown", 10);
    assert_eq!(
        hit_paths(&hits),
        vec![
            (IndexId::Skill, ".claude/skills/review.md".to_string()),
            (IndexId::Spec, "specifications/wtc.md".to_string()),
        ],
        "an untyped source file is findable in neither index"
    );
}

#[test]
fn indexing_writes_nothing_anywhere_under_the_project() {
    // BMI-FR-26: no project file, no `.synthesis/` content — `cache/` included
    // — and nothing under `app_data_dir()`. Asserted over the whole tree,
    // including a pre-existing `.synthesis/cache/`, because a check that one
    // path is absent passes for a fixture that never created it.
    let dir = project_with_artifacts();
    let root = crate::changes::canonicalize_lenient(dir.path());
    std::fs::create_dir_all(root.join(".synthesis/cache")).unwrap();
    std::fs::write(root.join(".synthesis/cache/existing"), b"untouched").unwrap();

    let before = tree_fingerprint(&root);
    assert!(before.len() >= 4, "precondition: the fixture has content");

    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));
    let generation = indexer.generation();
    indexer.run_pass(&handle, &crate::fs::RootFs::for_root(&root), PassScope::ALL, generation);
    // And a query, which must be a pure in-memory lookup.
    let _ = search(&indexer, &[], "teardown", 10);

    assert_eq!(
        tree_fingerprint(&root),
        before,
        "a build and a query leave every file under the project byte-identical"
    );
}

#[test]
fn a_pass_terminates_its_progress_operation_and_leaves_nothing_in_flight() {
    // BMI-FR-22 / PRG-FR-09.
    let dir = project_with_artifacts();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));
    let generation = indexer.generation();
    indexer.run_pass(&handle, &crate::fs::RootFs::for_root(&root), PassScope::ALL, generation);

    let in_flight = app.state::<crate::progress::ProgressRegistry>().in_flight();
    assert!(
        in_flight.iter().all(|op| op.kind != "index"),
        "no index operation may be left running: {in_flight:?}"
    );
}

// BMI contract `request_pass(scope)`, EMB-FR-KPWZ: each pass takes the next
// number when it starts, also a pass whose result is dropped, so a consumer can
// tell a pass that started after a moment from one that started before it.
#[test]
fn each_pass_takes_the_next_number_when_it_starts() {
    let dir = project_with_artifacts();
    let root = crate::fs::RootFs::for_root(crate::changes::canonicalize_lenient(dir.path()));
    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&root);
    assert_eq!(indexer.passes_started(), 0);

    let generation = indexer.generation();
    assert!(indexer.run_pass(&handle, &root, PassScope::ARTIFACTS, generation).is_some());
    assert_eq!(indexer.passes_started(), 1);

    indexer.mount(&root);
    assert!(indexer.run_pass(&handle, &root, PassScope::ALL, generation).is_none());
    assert_eq!(indexer.passes_started(), 2, "a dropped pass also takes a number");
}

#[test]
fn a_pass_whose_root_moved_under_it_publishes_nothing() {
    // BMI-FR-25: a result describing a checkout the application has stopped
    // reading is dropped rather than published.
    let dir = project_with_artifacts();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));
    let stale_generation = indexer.generation();
    // The worktree changed while the pass was in flight.
    indexer.mount(&scratch_root("elsewhere"));

    assert!(
        indexer
            .run_pass(
                &handle,
                &crate::fs::RootFs::for_root(&root),
                PassScope::ALL,
                stale_generation
            )
            .is_none(),
        "the pass abandons its result"
    );
    assert!(search(&indexer, &[], "teardown", 10).is_empty());
}

#[test]
fn an_oversized_file_is_skipped_and_a_readable_one_beside_it_is_not() {
    // BMI-FR-09 over a real file, so the ceiling is exercised through
    // `read_bounded` rather than through a hand-made skip.
    let dir = tempfile::TempDir::new().unwrap();
    let root = &crate::fs::RootFs::for_root(dir.path());
    std::fs::create_dir_all(root.join("specifications")).unwrap();
    // A file with this length and nearly no content on the disk.
    std::fs::write(root.join("specifications/big.md"), "xxxx").unwrap();
    let big = std::fs::OpenOptions::new().write(true).open(root.join("specifications/big.md"));
    big.unwrap().set_len(MAX_READ_BYTES + 1).unwrap();
    // The bytes of a picture count for the read alone, and leave the memory after it.
    let picture = "iVBORw0KGgo+/A==".repeat(200_000);
    std::fs::write(
        root.join("specifications/picture.md"),
        format!("# Panel\n\n![It](data:image/png;base64,{picture})\n\nteardown\n"),
    )
    .unwrap();
    let text = read_bounded(root, &root.join("specifications/picture.md")).expect("it is read");
    assert_eq!(text, "# Panel\n\n![It](data:image/png)\n\nteardown\n");
    std::fs::write(root.join("specifications/small.md"), "teardown\n").unwrap();

    assert!(read_bounded(&crate::fs::RootFs::for_root(root), &root.join("specifications/big.md"))
        .is_err());
    assert_eq!(
        read_bounded(&crate::fs::RootFs::for_root(root), &root.join("specifications/small.md"))
            .unwrap(),
        "teardown\n"
    );
    // The reason names the shape of what was refused, never the contents.
    let reason =
        read_bounded(&crate::fs::RootFs::for_root(root), &root.join("specifications/big.md"))
            .unwrap_err();
    assert!(reason.contains("ceiling"), "{reason}");
    assert!(
        !reason.contains("xxxx"),
        "a skip reason names the shape of what was refused, never the file's \
         own content: {reason}"
    );
}

#[test]
fn a_file_that_is_not_utf8_is_skipped_rather_than_failing_the_pass() {
    // BMI-FR-09.
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("binary.md");
    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x01]).unwrap();
    let reason = read_bounded(&crate::fs::RootFs::for_root(dir.path()), &path).unwrap_err();
    assert_eq!(reason, "not valid UTF-8 text");
}

#[test]
fn a_pass_picks_up_a_file_created_after_the_previous_one() {
    // BMI-FR-15 / BMI-FR-18 end to end: a pull, a checkout, and an ordinary
    // creation all reach the index through this same reconciliation.
    let dir = project_with_artifacts();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));
    let generation = indexer.generation();
    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert!(search(&indexer, &[], "reconciliation", 10).is_empty());

    std::fs::write(
        root.join("specifications/new.md"),
        "# New\n\nA fresh reconciliation of the tree.\n",
    )
    .unwrap();
    // The scan's candidate list is what a pass reads, and the watcher is what
    // keeps it current; here the invalidation is explicit because no watcher is
    // mounted in this test.
    app.state::<CandidateStore>().invalidate();
    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );

    assert_eq!(
        hit_paths(&search(&indexer, &[], "reconciliation", 10)),
        vec![(IndexId::Spec, "specifications/new.md".to_string())]
    );

    // And a deletion takes it back out.
    std::fs::remove_file(root.join("specifications/new.md")).unwrap();
    app.state::<CandidateStore>().invalidate();
    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert!(search(&indexer, &[], "reconciliation", 10).is_empty());
}

#[test]
fn a_type_assignment_invalidates_the_candidate_list_so_the_next_pass_moves_the_file() {
    // BMI-FR-17, over the synchronous route: the one `assign_artifact_type`
    // takes, which publishes the reclassification itself rather than waiting for
    // the watcher to carry `.synthesis/library.toml` a debounce window later.
    // Driven with no watcher at all, so what it pins is that the invalidation is
    // load-bearing — without it the pass goes on reading a candidate list that
    // still reports the old type and the file never moves, which is what the
    // middle third asserts.
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::changes::canonicalize_lenient(dir.path());
    std::fs::create_dir_all(root.join("notes")).unwrap();
    std::fs::write(root.join("notes/x.md"), "# X\n\nteardown material\n").unwrap();

    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    let candidates = app.state::<CandidateStore>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));
    let generation = indexer.generation();

    // Untyped: the file belongs to no index (BMI-FR-03).
    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert!(candidates.is_mounted(), "the pass mounted the candidate list");
    assert!(search(&indexer, &[], "teardown", 10).is_empty());

    crate::scanning::assign(
        &crate::fs::RootFs::for_root(&root),
        "notes/x.md",
        ArtifactType::Scenario,
        crate::scanning::Scope::File,
    )
    .unwrap();

    // The assignment alone changes nothing a pass can see: the mounted list
    // still carries the old classification.
    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert!(
        search(&indexer, &[], "teardown", 10).is_empty(),
        "a stale candidate list must not be what makes this pass"
    );

    crate::library::republish_classification(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        &candidates,
        "notes/x.md",
    );
    // ASC-FR-HPUY: the mounted index classifies the path again at once.
    let reclassified = candidates.candidates(&crate::fs::RootFs::for_root(&root));
    assert_eq!(
        reclassified.iter().find(|c| c.path == "notes/x.md").and_then(|c| c.artifact_type),
        Some(ArtifactType::Scenario),
        "the index carries the new classification, so the next enumeration moves the file"
    );

    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert_eq!(
        hit_paths(&search(&indexer, &[], "teardown", 10)),
        vec![(IndexId::Scenario, "notes/x.md".to_string())],
        "the file moves to the index its new type names"
    );
}

#[test]
fn an_inconsistent_task_contributes_nothing_to_the_tasks_index() {
    // BMI-FR-04 / DRS-FR-11: the tasks index holds one file per task — that
    // task's prompt. A task whose `files/` is not the single prompt DRS-FR-11
    // requires has no prompt to index, and choosing one of its files would be
    // choosing one on the author's behalf (DRS-FR-15), so it contributes none.
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let rooted = crate::fs::RootFs::for_root(&root);
    std::fs::create_dir_all(root.join(".synthesis/drafts")).unwrap();

    let good = crate::tasks::create_task_at_root(&rooted, Some("Good")).unwrap();
    let broken = crate::tasks::create_task_at_root(&rooted, Some("Broken")).unwrap();

    // Both prompts carry the term, so only the invariant can separate them.
    for created in [&good, &broken] {
        let abs =
            crate::tasks::task_file_abs_path(&rooted, &created.task.id, &created.file).unwrap();
        std::fs::write(&abs, "# P\n\nteardown material\n").unwrap();
    }
    // A second file under `files/` is exactly what DRS-FR-13 forbids anyone to
    // create, so finding one means something outside this application made it.
    let broken_files = crate::tasks::task_file_abs_path(&rooted, &broken.task.id, &broken.file)
        .unwrap()
        .parent()
        .unwrap()
        .join("intruder.md");
    std::fs::write(&broken_files, "teardown material\n").unwrap();

    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&rooted);
    let generation = indexer.generation();
    indexer.run_pass(&handle, &rooted, PassScope::TASKS, generation);

    let hits = search(&indexer, &[IndexId::Tasks], "teardown", 10);
    assert_eq!(
        hits.iter().map(|h| h.task_id.clone()).collect::<Vec<_>>(),
        vec![Some(good.task.id.clone())],
        "only the consistent task's prompt is indexed"
    );
}

#[test]
fn nothing_of_a_task_but_its_live_prompt_is_indexed_anywhere() {
    // BMI-FR-04 / DRS-FR-11: the tasks index holds each task's **current live
    // prompt** and nothing else of what its folder carries. An accepted history
    // entry, a proposal candidate, a comment log with an attachment, and the
    // conversation log are none of them indexed — which is what makes
    // `../tools/DST-task-search-tool.md`'s promise (DST-FR-04) a property of
    // the index's membership rather than of that tool's restraint.
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::changes::canonicalize_lenient(dir.path());
    let rooted = crate::fs::RootFs::for_root(&root);
    std::fs::create_dir_all(root.join(".synthesis/drafts")).unwrap();

    let created = crate::tasks::create_task_at_root(&rooted, Some("Live")).unwrap();
    let id = created.task.id.clone();
    let prompt = crate::tasks::task_file_abs_path(&rooted, &id, &created.file).unwrap();
    std::fs::write(&prompt, "# P\n\nthe live prompt mentions teardown\n").unwrap();

    // Everything beside the prompt, each carrying a term the prompt does not.
    let task_dir = crate::tasks::task_dir(&rooted, &id).unwrap();
    std::fs::write(task_dir.join("history/e1.snapshot"), "sarcophagus in a snapshot\n").unwrap();
    std::fs::write(task_dir.join("history/e1.toml"), "id = \"e1\"\n").unwrap();
    std::fs::write(task_dir.join("proposals/p1.md"), "sarcophagus in a candidate\n").unwrap();
    std::fs::create_dir_all(task_dir.join("proposals/blobs")).unwrap();
    std::fs::write(task_dir.join("proposals/blobs/abc123.md"), "sarcophagus in an attachment\n")
        .unwrap();
    std::fs::write(task_dir.join("conversation.jsonl"), "sarcophagus in a conversation\n").unwrap();

    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    indexer.mount(&rooted);
    let generation = indexer.generation();
    indexer.run_pass(&handle, &rooted, PassScope::ALL, generation);

    // Across **every** index, not the tasks index alone: the claim is that this
    // material is indexed nowhere at all.
    assert!(
        search(&indexer, &[], "sarcophagus", 10).is_empty(),
        "no snapshot, candidate, comment, attachment, or conversation is indexed",
    );
    assert_eq!(
        search(&indexer, &[], "teardown", 10).iter().map(|h| h.task_id.clone()).collect::<Vec<_>>(),
        vec![Some(id)],
        "the live prompt is indexed, once, in the tasks index",
    );
}

#[test]
fn a_folder_scope_assignment_moves_the_files_that_inherit_it() {
    // BMI-FR-17's other clause — "or through a folder-scope assignment that
    // changes what it inherits". The test above covers the `Scope::File` half;
    // this covers the inherited half, which nothing else exercises.
    //
    // Deliberately NOT named for an external arrival: no watcher runs here and
    // the `invalidate()` below stands in for one, exactly as this file's other
    // structural tests do. What this proves is the second half of the chain —
    // GIVEN the invalidation, the files that merely *inherit* the new type move
    // to its index. The first half, that an external write to the attribution
    // file produces that invalidation at all, is pinned in `watcher.rs` by
    // `an_external_attribution_write_invalidates_the_candidate_list`. Neither
    // half means much without the other, so they name each other.
    let dir = tempfile::TempDir::new().unwrap();
    let root = crate::changes::canonicalize_lenient(dir.path());
    std::fs::create_dir_all(root.join(".synthesis")).unwrap();
    std::fs::create_dir_all(root.join("notes")).unwrap();
    std::fs::write(root.join("notes/a.md"), "# A\n\nteardown material\n").unwrap();
    std::fs::write(root.join("notes/b.md"), "# B\n\nteardown material\n").unwrap();

    let app = mounted_app();
    let handle = app.handle().clone();
    let indexer = app.state::<Bm25Indexer>();
    let candidates = app.state::<CandidateStore>();
    indexer.mount(&crate::fs::RootFs::for_root(&root));
    let generation = indexer.generation();

    // Neither file carries or infers a type, so neither belongs to any index.
    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert!(
        search(&indexer, &[], "teardown", 10).is_empty(),
        "precondition: unclassified files are indexed nowhere (BMI-FR-03)"
    );

    // The folder gains a type. No file's own path or content changed — only
    // what they inherit (ASC-FR-06).
    crate::scanning::assign(
        &crate::fs::RootFs::for_root(&root),
        "notes",
        ArtifactType::Scenario,
        crate::scanning::Scope::Folder,
    )
    .unwrap();
    candidates.invalidate();

    indexer.run_pass(
        &handle,
        &crate::fs::RootFs::for_root(&root),
        PassScope::ARTIFACTS,
        generation,
    );
    assert_eq!(
        hit_paths(&search(&indexer, &[], "teardown", 10)),
        vec![
            (IndexId::Scenario, "notes/a.md".to_string()),
            (IndexId::Scenario, "notes/b.md".to_string()),
        ],
        "every file inheriting the folder's new type enters that type's index"
    );
}
