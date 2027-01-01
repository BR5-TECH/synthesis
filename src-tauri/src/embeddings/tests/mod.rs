//! Service-level tests: the switches, readiness, the job queue, the triggers,
//! and the failures, on a mock app with the fake embedder. Jobs run
//! synchronously through `run_until_idle` at an explicit time, so no test
//! waits for real time. A test acts during a running job through the fake's
//! `on_embed` hook, never through a sleep.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use git2::Repository;
use tauri::Manager;

use super::layers::test_support::{commit, init};
use super::model::fake::{FakeFactory, Log};
use super::service::{JobKind, ModelState, Phase};
use super::*;
use crate::bm25_index::{Bm25Indexer, PassScope};

mod documents;
mod failures;
mod git_moves;
mod jobs;
mod projects;
mod search;
mod switches;
mod tickets;

const SPEC_A: &str =
    "# Worktrees\n\nHow a worktree is torn down.\n\n# Branches\n\nHow a branch is created.";
const SPEC_B: &str = "# Search\n\nThe search bar finds files by their text.";

/// Past the 2-second debounce, whatever the clock read when it was set.
const LATER: Duration = Duration::from_secs(3600);

struct Harness {
    app: tauri::App<tauri::test::MockRuntime>,
    repo_dir: tempfile::TempDir,
    store_dir: tempfile::TempDir,
    _settings_dir: tempfile::TempDir,
    repo: Repository,
    log: Arc<Log>,
    rooted: crate::fs::RootFs,
    store_root: crate::fs::RootFs,
}

impl Harness {
    fn new() -> Harness {
        Harness::with_files(&[("specifications/a.md", SPEC_A), ("specifications/b.md", SPEC_B)])
    }

    fn with_files(files: &[(&str, &str)]) -> Harness {
        let (factory, log) = FakeFactory::new();
        Harness::with_factory(files, factory, log)
    }

    fn with_factory(files: &[(&str, &str)], factory: FakeFactory, log: Arc<Log>) -> Harness {
        Harness::build(files, factory, log, false)
    }

    /// A harness whose service starts its worker thread for real, through
    /// `ensure_worker`. Its tests leave embeddings off, so the worker finds no
    /// work and the test thread alone drives what happens.
    fn spawning() -> Harness {
        let (factory, log) = FakeFactory::new();
        Harness::build(&[("specifications/a.md", SPEC_A)], factory, log, true)
    }

    fn build(
        files: &[(&str, &str)],
        factory: FakeFactory,
        log: Arc<Log>,
        spawn_worker: bool,
    ) -> Harness {
        let repo_dir = tempfile::tempdir().unwrap();
        let repo = init(repo_dir.path());
        commit(&repo, files);
        let store_dir = tempfile::tempdir().unwrap();
        let settings_dir = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_app();
        app.manage(Bm25Indexer::default());
        app.manage(crate::progress::ProgressRegistry::default());
        app.manage(crate::scanning::CandidateStore::default());
        app.manage(crate::scanning::AttributionBaseline::default());
        app.manage(crate::project::ProjectState::default());
        app.manage(crate::global_settings::GlobalSettingsStore::with_path(
            settings_dir.path().join("synthesis.toml"),
        ));
        app.manage(EmbeddingsService::new(Box::new(factory), spawn_worker));
        let rooted = crate::fs::RootFs::for_root(repo_dir.path());
        let store_root = crate::fs::RootFs::for_root(store_dir.path());
        Harness {
            app,
            repo_dir,
            store_dir,
            _settings_dir: settings_dir,
            repo,
            log,
            rooted,
            store_root,
        }
    }

    fn service(&self) -> tauri::State<'_, EmbeddingsService> {
        self.app.state::<EmbeddingsService>()
    }

    fn handle(&self) -> &tauri::AppHandle<tauri::test::MockRuntime> {
        self.app.handle()
    }

    fn enable(&self) {
        self.service().apply_settings(EmbeddingsRecord { enabled: true, model: None });
    }

    /// Mount the content root on both indexes, as `remount_content_root` does:
    /// the embeddings index after the BM25 indexer, before any pass.
    fn mount(&self, mode: ProjectEmbeddingsMode) {
        self.mount_with_store(mode, Some(self.store_root.clone()));
    }

    fn mount_with_store(&self, mode: ProjectEmbeddingsMode, store_dir: Option<crate::fs::RootFs>) {
        let indexer = self.app.state::<Bm25Indexer>();
        indexer.mount(&self.rooted);
        self.service().mount(MountInput {
            key: "project".to_string(),
            git: true,
            root: self.repo_dir.path().to_path_buf(),
            store_dir,
            mode,
            generation: indexer.generation(),
        });
    }

    /// Run one BM25 pass; its publish reaches the service.
    fn pass(&self) {
        pass_on(self.handle(), &self.rooted);
    }

    /// Run one BM25 pass of `scope` only, as one trigger channel asks for it.
    fn pass_scope(&self, scope: PassScope) {
        pass_scope_on(self.handle(), &self.rooted, scope);
    }

    /// EMB-FR-KPWZ: a Git change that the root check finds, then the BM25 pass
    /// that the service asks for after it. The pass runs here, on the test
    /// thread, because the service starts none in a test. It does not make the
    /// candidate list new itself: the service must do that.
    fn git_change(&self) {
        let asked = self.passes_asked();
        self.service().request_root_check();
        self.settle(Instant::now());
        assert_eq!(self.passes_asked(), asked + 1, "the service asks for a pass");
        self.requested_pass();
    }

    /// How many BM25 passes the service asked for (EMB-FR-KPWZ).
    fn passes_asked(&self) -> usize {
        let asked = self.service().passes_asked.lock().unwrap().clone();
        assert!(asked.iter().all(|scope| *scope == PassScope::ARTIFACTS), "{asked:?}");
        asked.len()
    }

    /// One BM25 pass of the artifact indexes with the candidate list as it
    /// stands, as the pass that the service asks for runs.
    fn requested_pass(&self) {
        let indexer = self.app.state::<Bm25Indexer>();
        let generation = indexer.generation();
        indexer.run_pass(self.handle(), &self.rooted, PassScope::ARTIFACTS, generation);
    }

    /// Whether an evaluation waits for a fresh BM25 pass (EMB-FR-KPWZ).
    fn awaiting(&self) -> bool {
        self.service().lock().project.as_ref().is_some_and(|p| p.pending.awaiting.is_some())
    }

    /// Whether an incremental pass is due (EMB-FR-WWMW).
    fn incremental_due(&self) -> bool {
        self.service().lock().project.as_ref().is_some_and(|p| p.pending.incremental_at.is_some())
    }

    fn settle(&self, now: Instant) {
        self.service().run_until_idle(self.handle(), now);
    }

    /// Enable, mount, index, and settle: a project whose index is ready.
    fn ready(&self) {
        self.enable();
        self.mount(ProjectEmbeddingsMode::UseGlobal);
        self.pass();
        self.settle(Instant::now());
        assert_eq!(self.phase(), Some(Phase::Ready));
    }

    fn write(&self, path: &str, text: &str) {
        let full = self.repo_dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn phase(&self) -> Option<Phase> {
        self.service().status().project.map(|p| p.state)
    }

    fn embedded(&self) -> usize {
        self.log.embedded.load(Ordering::SeqCst)
    }

    fn texts(&self) -> Vec<String> {
        self.log.texts.lock().unwrap().clone()
    }

    fn jobs(&self) -> Vec<JobKind> {
        self.service().jobs_run.lock().unwrap().clone()
    }

    fn ready_for_spec(&self) -> bool {
        self.service().ready_view(crate::bm25_index::IndexId::Spec).is_some()
    }

    fn store_file(&self) -> std::path::PathBuf {
        self.store_dir.path().join(super::store::STORE_FILE)
    }

    /// Run `hook` inside the next embedding call of a job.
    fn during_next_embed(&self, hook: impl FnOnce() + Send + 'static) {
        *self.log.on_embed.lock().unwrap() = Some(Box::new(hook));
    }
}

/// One BM25 pass of `root`, with the candidate list invalidated first — as the
/// watcher does on every change, since a test writes files directly.
fn pass_on(app: &tauri::AppHandle<tauri::test::MockRuntime>, root: &crate::fs::RootFs) {
    pass_scope_on(app, root, PassScope::ALL);
}

fn pass_scope_on(
    app: &tauri::AppHandle<tauri::test::MockRuntime>,
    root: &crate::fs::RootFs,
    scope: PassScope,
) {
    app.state::<crate::scanning::CandidateStore>().invalidate();
    let indexer = app.state::<Bm25Indexer>();
    let generation = indexer.generation();
    indexer.run_pass(app, root, scope, generation);
}

/// Every record of the shared log buffer, rendered, for a leak scan by a
/// sentinel unique to the test.
fn rendered_log() -> String {
    use crate::logging::{LogFilter, LogLevel, BUFFER};
    serde_json::to_string(
        &BUFFER
            .query(&LogFilter { min_level: LogLevel::Debug, ..LogFilter::default() }, None, 100_000)
            .unwrap()
            .records,
    )
    .unwrap()
}
