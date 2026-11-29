//! The jobs: first indexing, the project-open check, incremental passes and
//! their debounce, branch and root changes, model switches, and Reindex.

use super::*;

// EMB-FR-NNOK, EMB-FR-OVPR, EMB-FR-BLHF, EMB-FR-RFNF: turning embeddings on
// downloads the model, then the first indexing runs once the BM25 snapshot is
// published; until it ends vector search is not ready. The store is one file
// in the repository store and nothing else.
#[test]
fn enabling_downloads_the_model_then_indexes_the_project() {
    let h = Harness::new();
    h.enable();
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.settle(Instant::now());
    assert_eq!(h.log.downloads.load(Ordering::SeqCst), 1);
    assert_eq!(h.service().status().model_state, ModelState::Ready);
    assert_eq!(h.phase(), Some(Phase::Preparing), "the snapshot is not published yet");
    assert!(!h.ready_for_spec());

    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.jobs(), [JobKind::FirstIndexing]);
    assert_eq!(h.phase(), Some(Phase::Ready));
    assert!(h.ready_for_spec());
    assert_eq!(h.embedded(), 3);
    let project = h.service().status().project.unwrap();
    assert_eq!(project.spec_chunks, 3);
    assert_eq!(project.git, "repository");
    assert_eq!(project.branch.as_deref(), Some("main"));
    assert_eq!(project.root_branch.as_deref(), Some("main"));
    assert!(project.root_tip.is_some());
    assert!(h.store_file().exists());
    assert!(!h.repo_dir.path().join(store::STORE_FILE).exists());
}

// EMB-FR-NNOK: a model the cache holds loads with no download.
#[test]
fn a_cached_model_loads_without_a_download() {
    let (factory, log) = FakeFactory::new();
    *factory.cached.lock().unwrap() = true;
    let h = Harness::with_factory(&[("specifications/a.md", SPEC_A)], factory, log);
    h.ready();
    assert_eq!(h.log.downloads.load(Ordering::SeqCst), 0);
    assert_eq!(h.service().status().model_state, ModelState::Ready);
}

// EMB-FR-WWMW, EMB-FR-BZZT, EMB-FR-YLBN, EMB-FR-HWRQ, EMB-FR-IRQA: edits
// collapse into one incremental pass after the 2-second window; only the
// changed chunks are embedded, and search stays ready during the window.
#[test]
fn edits_are_debounced_into_one_incremental_pass() {
    let h = Harness::new();
    h.ready();
    let before = h.embedded();
    let jobs = h.jobs().len();

    // Taken before the first touching publish, so it is earlier than any
    // deadline that publish sets, however slow the machine is.
    let earlier = Instant::now();
    h.write("specifications/b.md", "# Search\n\nThe search bar ranks files by meaning.");
    h.pass();
    h.write("specifications/c.md", "# Third\n\nAnother specification.");
    h.pass();
    h.settle(earlier);
    assert_eq!(h.embedded(), before, "nothing runs inside the window");
    assert!(h.ready_for_spec(), "search stays available");

    h.settle(Instant::now() + LATER);
    assert_eq!(h.jobs()[jobs..], [JobKind::Incremental], "one pass");
    assert_eq!(h.embedded(), before + 2, "the two changed chunks");
    assert_eq!(h.phase(), Some(Phase::Ready));
}

// EMB-FR-WWMW: the window starts at the first change of a burst and lasts 2
// seconds. A later change inside it does not move the deadline, and the one
// pass takes in both changes. The deadline comes from the clock at each
// publish, so the checks use the instants read just before and just after the
// first publish, which hold on a runner of any speed.
#[test]
fn the_window_starts_at_the_first_change_and_a_later_change_does_not_extend_it() {
    // The 2 seconds of the requirement, not the constant, so a changed window fails here.
    let debounce = Duration::from_secs(2);
    let h = Harness::new();
    h.ready();
    let before = h.embedded();
    let jobs = h.jobs().len();

    h.write("specifications/b.md", "# Search\n\nThe search bar ranks files by meaning.");
    let first_before = Instant::now();
    h.pass_scope(PassScope::ARTIFACTS);
    let first_after = Instant::now();
    h.write("specifications/c.md", "# Third\n\nAnother specification.");
    h.pass_scope(PassScope::ARTIFACTS);

    h.settle(first_before + debounce - Duration::from_millis(1));
    assert_eq!(h.jobs().len(), jobs, "nothing runs inside the window");
    assert!(h.incremental_due());

    h.settle(first_after + debounce);
    assert_eq!(h.jobs()[jobs..], [JobKind::Incremental], "one pass at the end of the window");
    assert_eq!(h.embedded(), before + 2, "the pass takes in both changes");
    assert!(!h.incremental_due());
}

// EMB-FR-HWRQ, EMB-FR-VFPV: a publish that touched no specification and no
// document starts no job; a change to a file that is not a specification is
// not embedded.
#[test]
fn a_change_outside_the_specifications_starts_no_job() {
    let h = Harness::new();
    h.ready();
    let jobs = h.jobs().len();
    h.service().index_published(
        Published { touched: false, artifacts_pass: None },
        h.app.state::<Bm25Indexer>().generation(),
        Instant::now(),
    );
    h.write("src/main.rs", "// worktree teardown, in code");
    h.write("notes/plan.md", "# Plan\n\nworktree teardown notes");
    h.pass();
    h.settle(Instant::now() + LATER);
    assert_eq!(h.jobs().len(), jobs);
    assert!(h.texts().iter().all(|t| !t.contains("in code") && !t.contains("notes")));
}

// EMB-FR-HWRQ, EMB-FR-WWMW: a pass of the drafts or the notes part changes no
// chunk of this index, so it schedules no incremental pass. A pass of the
// artifact part, which the project watcher asks for on every change, schedules
// one, and that pass embeds the edited specification.
#[test]
fn a_drafts_or_notes_pass_schedules_no_incremental_pass_and_an_artifacts_pass_does() {
    let h = Harness::new();
    h.ready();
    let before = h.embedded();
    let jobs = h.jobs().len();
    h.write("specifications/b.md", "# Search\n\nThe search bar ranks files by meaning.");
    assert!(!h.incremental_due(), "nothing is due before the passes");

    h.pass_scope(PassScope::DRAFTS);
    assert!(!h.incremental_due(), "a drafts pass schedules nothing");
    h.pass_scope(PassScope::NOTES);
    assert!(!h.incremental_due(), "a notes pass schedules nothing");
    h.settle(Instant::now() + LATER);
    assert_eq!(h.jobs().len(), jobs);
    assert_eq!(h.embedded(), before);

    h.pass_scope(PassScope::ARTIFACTS);
    assert!(h.incremental_due(), "an artifacts pass schedules the pass");
    h.settle(Instant::now() + LATER);
    assert_eq!(h.jobs()[jobs..], [JobKind::Incremental]);
    assert_eq!(h.embedded(), before + 1, "the edited chunk only");
    assert!(!h.incremental_due());
}

// EMB-FR-VFPV: only specification and document chunks are embedded — skills,
// source files, and other Markdown are not.
#[test]
fn only_specifications_are_embedded() {
    let h = Harness::with_files(&[
        ("specifications/a.md", SPEC_A),
        (
            ".claude/skills/demo/SKILL.md",
            "---\nname: demo\ndescription: skill text\n---\nskill body",
        ),
        ("src/main.rs", "fn main() { /* source text */ }"),
        ("docs/guide.md", "# Guide\n\nguide text"),
    ]);
    h.ready();
    let texts = h.texts();
    assert_eq!(texts.len(), 2);
    assert!(texts.iter().all(|t| t.contains("worktree") || t.contains("branch")));
}

// EMB-FR-OAJQ, EMB-FR-HWRQ: a file that gains the `spec` type enters the
// layer with its chunks, and one that loses it leaves.
#[test]
fn a_type_change_moves_a_file_into_and_out_of_the_layer() {
    let h = Harness::with_files(&[
        ("specifications/a.md", SPEC_A),
        ("notes/assigned.md", "# Assigned\n\nassigned text"),
    ]);
    h.ready();
    assert_eq!(h.service().status().project.unwrap().spec_chunks, 2);

    h.write(
        ".synthesis/library.toml",
        "[assignments.\"notes/assigned.md\"]\ntype = \"spec\"\nscope = \"file\"\n",
    );
    h.pass();
    h.settle(Instant::now() + LATER);
    assert_eq!(h.service().status().project.unwrap().spec_chunks, 3);

    h.write(".synthesis/library.toml", "");
    h.pass();
    h.settle(Instant::now() + LATER);
    assert_eq!(h.service().status().project.unwrap().spec_chunks, 2);
}

// EMB-FR-SWRV, EMB-FR-BZZT: a change published while a job runs is embedded
// by an incremental pass after the job.
#[test]
fn a_change_during_a_running_job_is_embedded_after_it() {
    let h = Harness::new();
    h.enable();
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    let app = h.handle().clone();
    let root = h.rooted.clone();
    let path = h.repo_dir.path().join("specifications/c.md");
    h.during_next_embed(move || {
        std::fs::write(&path, "# Third\n\nWritten during the first indexing.").unwrap();
        pass_on(&app, &root);
    });
    h.settle(Instant::now());
    assert_eq!(h.jobs(), [JobKind::FirstIndexing]);
    assert_eq!(h.service().status().project.unwrap().spec_chunks, 3, "the job read its snapshot");

    h.settle(Instant::now() + LATER);
    assert_eq!(h.jobs(), [JobKind::FirstIndexing, JobKind::Incremental]);
    assert_eq!(h.service().status().project.unwrap().spec_chunks, 4);
}

// EMB-FR-SWRV, EMB-FR-HRYV: a Reindex requested while a job runs cancels it
// and runs in its place.
#[test]
fn a_reindex_cancels_a_running_job() {
    let h = Harness::new();
    h.enable();
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    let app = h.handle().clone();
    h.during_next_embed(move || {
        app.state::<EmbeddingsService>().request_reindex(ReindexScope::WholeTrace).unwrap();
    });
    h.settle(Instant::now());
    assert_eq!(h.jobs(), [JobKind::FirstIndexing, JobKind::Reindex]);
    assert_eq!(h.phase(), Some(Phase::Ready));
    assert_eq!(h.service().status().project.unwrap().spec_chunks, 3);
    assert!(h.app.state::<crate::progress::ProgressRegistry>().in_flight().is_empty());
}

// EMB-FR-HRYV: a Reindex runs as a job of its own; vector search is not
// ready until it ends.
#[test]
fn reindex_runs_and_returns_to_ready() {
    let h = Harness::new();
    h.ready();
    h.service().request_reindex(ReindexScope::WholeTrace).unwrap();
    assert_eq!(h.phase(), Some(Phase::Preparing));
    assert!(!h.ready_for_spec());
    h.settle(Instant::now());
    assert_eq!(h.embedded(), 6);
    assert_eq!(h.jobs().last(), Some(&JobKind::Reindex));
    assert_eq!(h.phase(), Some(Phase::Ready));
}

// EMB-FR-TGCL, EMB-FR-UJLS: a model switch downloads the new model and builds
// the store again with it; the old vectors are not reused.
#[test]
fn a_model_switch_embeds_everything_again() {
    let h = Harness::new();
    h.ready();
    assert_eq!(h.embedded(), 3);
    h.service()
        .apply_settings(EmbeddingsRecord { enabled: true, model: Some("AllMiniLML6V2".into()) });
    assert!(!h.ready_for_spec(), "BM25 only until the switch ends");
    h.settle(Instant::now());
    assert_eq!(h.embedded(), 6);
    assert_eq!(h.jobs().last(), Some(&JobKind::ModelSwitch));
    assert_eq!(h.phase(), Some(Phase::Ready));
    assert_eq!(h.service().status().model, "AllMiniLML6V2");
}

// EMB-FR-UTCB, EMB-FR-UJLS: after a model switch, the store of a project that
// was not open is stale and is built again when it opens.
#[test]
fn a_project_closed_during_a_model_switch_rebuilds_on_open() {
    let h = Harness::new();
    h.ready();
    h.service().unmount();
    h.service()
        .apply_settings(EmbeddingsRecord { enabled: true, model: Some("AllMiniLML6V2".into()) });
    h.settle(Instant::now());
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.jobs().last(), Some(&JobKind::StaleRebuild));
    assert_eq!(h.embedded(), 6);
    assert_eq!(h.phase(), Some(Phase::Ready));
}

// EMB-FR-JIJH, EMB-FR-UTWM: on project open a store that is not stale is
// kept, and only chunks changed while the application was closed are
// embedded.
#[test]
fn the_project_open_check_embeds_only_what_changed() {
    let h = Harness::new();
    h.ready();
    h.service().unmount();

    h.write("specifications/b.md", "# Search\n\nChanged while closed.");
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.embedded(), 4, "one changed chunk");
    assert_eq!(h.phase(), Some(Phase::Ready));
}

// EMB-FR-NHQG, EMB-FR-PYCS, EMB-FR-DCXI: a branch change evaluates the layers
// again by difference only; back on the root branch nothing is embedded, and
// the documents layer is the same layer throughout.
#[test]
fn a_branch_change_embeds_only_its_difference() {
    let h = Harness::new();
    h.ready();
    let documents_layer = |h: &Harness| {
        h.service().lock().project.as_ref().unwrap().outcome.as_ref().unwrap().documents_layer
    };
    let docs = documents_layer(&h);

    let head = h.repo.head().unwrap().peel_to_commit().unwrap();
    h.repo.branch("feature", &head, false).unwrap();
    h.repo.set_head("refs/heads/feature").unwrap();
    h.write("specifications/b.md", "# Search\n\nFeature text.");
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.jobs().last(), Some(&JobKind::BranchUpdate));
    assert_eq!(h.embedded(), 4);
    assert_eq!(h.service().status().project.unwrap().branch.as_deref(), Some("feature"));

    h.repo.set_head("refs/heads/main").unwrap();
    h.write("specifications/b.md", SPEC_B);
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.embedded(), 4, "the root vectors serve main again");
    assert_eq!(documents_layer(&h), docs);
}

// EMB-FR-VQSK, EMB-FR-DQVX: a commit on the root branch moves the tip; the
// root check updates the root layer. A check with no move starts no job.
#[test]
fn a_root_tip_check_updates_the_root_layer() {
    let h = Harness::new();
    h.ready();
    let jobs = h.jobs().len();
    let asked = h.passes_asked();
    h.service().request_root_check();
    h.settle(Instant::now());
    assert_eq!(h.jobs().len(), jobs, "the tip did not move");
    assert_eq!(h.passes_asked(), asked, "a check with no move asks for no pass");

    let old_tip = h.service().status().project.unwrap().root_tip;
    commit(&h.repo, &[("specifications/c.md", "# Third\n\nA committed specification.")]);
    h.git_change();
    h.settle(Instant::now());
    let project = h.service().status().project.unwrap();
    assert_ne!(project.root_tip, old_tip);
    assert_eq!(project.spec_chunks, 4);
    assert_eq!(project.state, Phase::Ready);
    assert!(h.jobs()[jobs..].contains(&JobKind::RootUpdate));
}

// EMB-FR-HDFV: a fetch that moves only a remote-tracking ref does not move a
// tip that a local branch gives.
#[test]
fn a_remote_only_move_does_not_move_the_root_tip() {
    let h = Harness::new();
    h.repo.remote("origin", "https://example.invalid/r.git").unwrap();
    h.ready();
    let jobs = h.jobs().len();
    let tip = h.service().status().project.unwrap().root_tip;
    // A commit object the remote-tracking ref points at, reached by no local
    // branch.
    let tree = h.repo.head().unwrap().peel_to_tree().unwrap();
    let sig = git2::Signature::now("t", "t@example.com").unwrap();
    let parent = h.repo.head().unwrap().peel_to_commit().unwrap();
    let remote = h.repo.commit(None, &sig, &sig, "remote", &tree, &[&parent]).unwrap();
    h.repo.reference("refs/remotes/origin/main", remote, true, "fetch").unwrap();
    h.service().request_root_check();
    h.settle(Instant::now());
    assert_eq!(h.jobs().len(), jobs);
    assert_eq!(h.service().status().project.unwrap().root_tip, tip);
}

// EMB-FR-VVBY, EMB-FR-RFNF: indexing, a Reindex, and a root update change no
// file of the worktree, no ref, and no Git index, and create no `.synthesis/`.
#[test]
fn embedding_jobs_change_nothing_in_the_repository() {
    let h = Harness::new();
    let index_bytes = || std::fs::read(h.repo_dir.path().join(".git/index")).unwrap();
    let before_index = index_bytes();
    let before_head = h.repo.head().unwrap().target();
    h.ready();
    h.service().request_reindex(ReindexScope::WholeTrace).unwrap();
    h.settle(Instant::now());
    let statuses = h.repo.statuses(None).unwrap();
    assert!(statuses.is_empty(), "git status is clean");
    assert_eq!(index_bytes(), before_index);
    assert_eq!(h.repo.head().unwrap().target(), before_head);
    assert!(!h.repo_dir.path().join(".synthesis").exists());
}

// EMB-FR-RMZH: closing the project during a job cancels it and keeps the
// store on disk.
#[test]
fn closing_the_project_cancels_the_job_and_keeps_the_store() {
    let h = Harness::new();
    h.ready();
    h.service().request_reindex(ReindexScope::WholeTrace).unwrap();
    let app = h.handle().clone();
    h.during_next_embed(move || app.state::<EmbeddingsService>().unmount());
    h.settle(Instant::now());
    assert!(h.service().status().project.is_none());
    assert!(h.store_file().exists());
    assert!(h.app.state::<crate::progress::ProgressRegistry>().in_flight().is_empty());
}

// EMB-FR-RMZH: closing the project ends the worker thread and releases the
// loaded model. A later mount lets a new worker start and loads the model
// again.
#[test]
fn closing_the_project_ends_the_worker_and_releases_the_model() {
    let h = Harness::new();
    h.ready();
    assert!(h.service().embedder.lock().unwrap().is_some(), "a model is loaded");
    *h.service().worker_started.lock().unwrap() = true;
    let app = h.handle().clone();
    let worker = std::thread::spawn(move || {
        let service = app.state::<EmbeddingsService>();
        service.worker_loop(&app);
    });

    h.service().unmount();
    worker.join().expect("the worker thread ends");

    assert!(h.service().embedder.lock().unwrap().is_none(), "the model is released");
    assert!(!*h.service().worker_started.lock().unwrap(), "a new worker can start");
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.phase(), Some(Phase::Ready));
    assert!(h.service().embedder.lock().unwrap().is_some(), "the model loads again");
}

// EMB-FR-RMZH: while the project is closed, no job and no model load runs.
#[test]
fn a_closed_project_runs_no_work() {
    let h = Harness::new();
    h.ready();
    h.service().unmount();

    h.service()
        .apply_settings(EmbeddingsRecord { enabled: true, model: Some("AllMiniLML6V2".into()) });

    assert!(!h.service().run_next(h.handle(), Instant::now()), "nothing is due");
    assert!(h.service().embedder.lock().unwrap().is_none());
}

// EMB-FR-HDPR, EMB-FR-WJCW: each job registers one `embed` operation with
// its label and terminates it; nothing is left in flight.
#[test]
fn every_job_registers_and_terminates_one_embed_operation() {
    use tauri::Listener;
    let h = Harness::new();
    let seen = Arc::new(std::sync::Mutex::new(Vec::<serde_json::Value>::new()));
    let sink = seen.clone();
    h.app.listen(crate::progress::OPERATION_PROGRESS, move |event| {
        sink.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    h.ready();
    let seen = seen.lock().unwrap();
    let embed: Vec<&serde_json::Value> = seen.iter().filter(|op| op["kind"] == "embed").collect();
    let labels: std::collections::BTreeSet<&str> =
        embed.iter().filter_map(|op| op["label"].as_str()).collect();
    assert!(labels.contains("Downloading embedding model…"), "{labels:?}");
    assert!(labels.contains("Embedding specifications…"), "{labels:?}");
    assert!(embed.iter().any(|op| op["state"] == "finished"));
    assert!(h.app.state::<crate::progress::ProgressRegistry>().in_flight().is_empty());
}

// EMB-FR-ZFGT: every status change is published, and the last event equals
// the status.
#[test]
fn the_status_event_follows_the_status() {
    use tauri::Listener;
    let h = Harness::new();
    let last = Arc::new(std::sync::Mutex::new(None::<serde_json::Value>));
    let sink = last.clone();
    h.app.listen(EMBEDDINGS_STATUS_CHANGED, move |event| {
        *sink.lock().unwrap() = Some(serde_json::from_str(event.payload()).unwrap());
    });
    h.ready();
    let status = serde_json::to_value(h.service().status()).unwrap();
    assert_eq!(last.lock().unwrap().clone(), Some(status));
}

/// Take the worker threads that `ensure_worker` started so far.
fn spawned_workers(h: &Harness) -> Vec<std::thread::JoinHandle<()>> {
    std::mem::take(&mut *h.service().workers_spawned.lock().unwrap())
}

// EMB-FR-RMZH: `ensure_worker` starts one worker for a mounted project and no
// second one while it runs. After a close it starts none. After a new mount it
// starts exactly one new worker, which ends at the next close.
#[test]
fn a_close_lets_no_worker_start_and_a_new_mount_starts_one() {
    let h = Harness::spawning();
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.service().ensure_worker(h.handle());
    h.service().ensure_worker(h.handle());
    let first = spawned_workers(&h);
    assert_eq!(first.len(), 1, "one worker for the mount");

    h.service().unmount();
    for worker in first {
        worker.join().expect("the worker ends at the close");
    }
    h.service().ensure_worker(h.handle());
    assert!(spawned_workers(&h).is_empty(), "a closed project gets no worker");

    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.service().ensure_worker(h.handle());
    h.service().ensure_worker(h.handle());
    let second = spawned_workers(&h);
    assert_eq!(second.len(), 1, "exactly one new worker for the new mount");

    h.service().unmount();
    for worker in second {
        worker.join().expect("the new worker ends at the next close");
    }
    assert!(!*h.service().worker_started.lock().unwrap());
}

/// Start the worker loop on a thread of the test, as `ensure_worker` does.
fn start_worker(h: &Harness) -> std::thread::JoinHandle<()> {
    *h.service().worker_started.lock().unwrap() = true;
    let app = h.handle().clone();
    std::thread::spawn(move || {
        let service = app.state::<EmbeddingsService>();
        service.worker_loop(&app);
    })
}

/// Wait until the worker has marked itself ended. It does that before it takes
/// the model slot, so a test that holds the slot holds the worker there.
fn wait_until_the_worker_ends(h: &Harness) {
    while *h.service().worker_started.lock().unwrap() {
        std::thread::yield_now();
    }
}

// EMB-FR-RMZH: a close while something holds the model does not wait for it.
// The worker releases the model when it ends, after the holder lets it go.
#[test]
fn a_close_while_the_model_is_held_does_not_block_and_the_worker_releases_it() {
    let h = Harness::new();
    h.ready();
    let worker = start_worker(&h);
    let service = h.service();
    let slot = service.embedder.lock().unwrap();
    assert!(slot.is_some(), "a model is loaded");

    service.unmount();
    wait_until_the_worker_ends(&h);
    drop(slot);
    worker.join().expect("the worker ends");

    assert!(service.embedder.lock().unwrap().is_none(), "the model is released");
}

// EMB-FR-RMZH: a worker that ends releases only the model that was loaded
// when it read the model serial. A model that a newer mount loaded after that
// stays loaded.
#[test]
fn an_ending_worker_keeps_a_model_that_a_newer_mount_loaded() {
    let h = Harness::new();
    h.ready();
    let worker = start_worker(&h);
    let service = h.service();
    let mut slot = service.embedder.lock().unwrap();

    service.unmount();
    wait_until_the_worker_ends(&h);
    // The worker waits for the slot. A new mount loads its model into it, as
    // the model load does: under the slot lock, with a new serial.
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    let spec = super::catalog::find(&service.settings().model_id()).expect("the model");
    let embedder = service.factory.load(&spec).expect("the model loads");
    *slot = Some(super::service::LoadedModel { embedder, prefixes: spec.prefixes });
    service.embedder_serial.fetch_add(1, Ordering::SeqCst);
    drop(slot);
    worker.join().expect("the worker ends");

    assert!(service.embedder.lock().unwrap().is_some(), "the newer model stays loaded");
}

// EMB-FR-RMZH, EMB-FR-ZFGT: after a close the status reports no model as
// loaded. A new mount loads the model from the cache again, with no second
// download, and the status is `ready` again.
#[test]
fn after_a_close_the_status_reports_no_loaded_model() {
    let h = Harness::new();
    h.ready();
    assert_eq!(h.service().status().model_state, ModelState::Ready);

    h.service().unmount();

    let status = h.service().status();
    assert_eq!(status.model_state, ModelState::NotDownloaded);
    assert!(status.download.is_none());
    assert!(status.project.is_none());

    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.pass();
    h.settle(Instant::now());
    assert_eq!(h.service().status().model_state, ModelState::Ready);
    assert_eq!(h.log.downloads.load(Ordering::SeqCst), 1, "the cache holds the model");
}

// EMB-FR-RMZH, EMB-FR-KEGS: a close keeps a failed download failed, so a new
// mount does not start it again by itself.
#[test]
fn a_close_keeps_a_failed_download_failed() {
    let (factory, log) = FakeFactory::new();
    *factory.fail_download.lock().unwrap() = true;
    let h = Harness::with_factory(&[("specifications/a.md", SPEC_A)], factory, log);
    h.enable();
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.settle(Instant::now());
    assert_eq!(h.service().status().model_state, ModelState::Failed);

    h.service().unmount();
    assert_eq!(h.service().status().model_state, ModelState::Failed);
    h.mount(ProjectEmbeddingsMode::UseGlobal);
    h.settle(Instant::now());
    assert_eq!(h.log.downloads.load(Ordering::SeqCst), 1, "no automatic retry");
}
