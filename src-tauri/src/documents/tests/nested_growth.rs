//! A folder source follows the disk at any depth, through the watch, the
//! background refresh, and the degraded timer (DCL-FR-GORH, DCL-FR-ZZWW,
//! DCL-FR-HWLW, DCL-FR-UHWJ, DCL-FR-WABP, DCL-FR-NUGE).
//!
//! Every wait here is a wait for a state, with a bound that only ends a test
//! that failed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::Manager;

use super::*;
use crate::bm25_index::Bm25Indexer;
use crate::documents::lifecycle;
use crate::documents::model::Availability;
use crate::documents::watcher::{register_with_os, DocumentsWatcher, WatchReport};
use crate::global_settings::GlobalSettingsStore;

const KEY: &str = "/repo";
const BOUND: Duration = Duration::from_secs(30);

struct App {
    app: tauri::App<tauri::test::MockRuntime>,
    _store_dir: TempDir,
    _docs: TempDir,
    root: PathBuf,
}

impl App {
    fn new() -> App {
        App::with_watcher(DocumentsWatcher::default())
    }

    fn with_watcher(watcher: DocumentsWatcher) -> App {
        let store_dir = TempDir::new().unwrap();
        let docs = TempDir::new().unwrap();
        let app = tauri::test::mock_app();
        app.manage(FsAccessState::default());
        app.manage(GlobalSettingsStore::with_path(store_dir.path().join("synthesis.toml")));
        app.manage(DocumentsCollection::with_extractor(extract_as_text));
        app.manage(watcher);
        app.manage(Bm25Indexer::default());
        app.manage(crate::progress::ProgressRegistry::default());
        app.manage(crate::scanning::CandidateStore::default());
        let root = std::fs::canonicalize(docs.path()).unwrap();
        App { app, _store_dir: store_dir, _docs: docs, root }
    }

    fn handle(&self) -> tauri::AppHandle<tauri::test::MockRuntime> {
        self.app.handle().clone()
    }

    fn watcher(&self) -> tauri::State<'_, DocumentsWatcher> {
        self.app.state::<DocumentsWatcher>()
    }

    fn write(&self, relative: &str, content: &str) -> PathBuf {
        let path = self.root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }

    fn folder(&self, relative: &str) -> StoredSource {
        StoredSource {
            kind: SourceKind::Folder,
            path: self.root.join(relative).to_string_lossy().into_owned(),
        }
    }

    /// Open the collection as a project open does, and wait until the
    /// background refreshes of the open have ended, so a later file can enter
    /// only through the watch.
    fn open_folder(&self, relative: &str) {
        self.app
            .state::<GlobalSettingsStore>()
            .save_document_sources(KEY, vec![self.folder(relative)])
            .unwrap();
        lifecycle::on_content_root_mounted(&self.handle(), KEY);
        lifecycle::run_refresh(&self.handle());
        self.settle();
    }

    /// Open the collection with no background refresh, and run one refresh on
    /// this thread. Only that refresh, and what it asks for, then runs.
    fn open_quietly(&self, relative: &str) {
        self.app.state::<DocumentsCollection>().open(KEY, Ok(vec![self.folder(relative)]));
        lifecycle::run_refresh(&self.handle());
    }

    /// Wait until no refresh runs, none is asked for, and none waits for its
    /// delay.
    fn settle(&self) {
        let watcher = self.watcher();
        wait_until("the refreshes end", || {
            watcher.delayed.load(Ordering::SeqCst) == 0
                && !watcher.running.load(Ordering::SeqCst)
                && !watcher.pending.load(Ordering::SeqCst)
        });
    }

    fn names(&self) -> Vec<String> {
        self.app
            .state::<DocumentsCollection>()
            .snapshot()
            .map(|s| s.documents.into_iter().map(|d| d.name).collect())
            .unwrap_or_default()
    }

    fn wait_for_document(&self, name: &str) {
        wait_until(&format!("{name} in the collection"), || self.names().iter().any(|n| n == name));
    }

    fn close(&self) {
        lifecycle::on_project_closed(&self.handle());
    }
}

fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + BOUND;
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for {what}");
}

// DCL-FR-GORH: a file written into a new subfolder enters the collection.
#[test]
fn a_file_in_a_new_subfolder_enters_the_collection() {
    let t = App::new();
    t.write("refs/top.md", "top");
    t.open_folder("refs");
    t.write("refs/a/new.md", "new");
    t.wait_for_document("new.md");
    t.close();
}

// DCL-FR-GORH: a file in new nested subfolders enters the collection.
#[test]
fn a_file_in_new_nested_subfolders_enters_the_collection() {
    let t = App::new();
    t.write("refs/top.md", "top");
    t.open_folder("refs");
    t.write("refs/a/b/c/deep.md", "deep");
    t.wait_for_document("deep.md");
    t.write("refs/a/b/c/d/e/deeper.md", "deeper");
    t.wait_for_document("deeper.md");
    t.close();
}

// DCL-FR-GORH: a whole tree moved in at once enters the collection, files at
// every depth.
#[test]
fn a_tree_moved_in_at_once_enters_the_collection() {
    let t = App::new();
    t.write("refs/top.md", "top");
    t.open_folder("refs");
    t.write("outside/tree/one.md", "one");
    t.write("outside/tree/x/two.txt", "two");
    t.write("outside/tree/x/y/three.md", "three");
    std::fs::rename(t.root.join("outside/tree"), t.root.join("refs/tree")).unwrap();
    t.wait_for_document("one.md");
    t.wait_for_document("two.txt");
    t.wait_for_document("three.md");
    t.close();
}

// DCL-FR-GORH: a nested subfolder that existed before, with nothing in it,
// takes a new file.
#[test]
fn a_file_in_an_existing_empty_nested_subfolder_enters_the_collection() {
    let t = App::new();
    t.write("refs/top.md", "top");
    std::fs::create_dir_all(t.root.join("refs/a/b/c")).unwrap();
    t.open_folder("refs");
    t.write("refs/a/b/c/late.md", "late");
    t.wait_for_document("late.md");
    t.close();
}

// DCL-FR-ZZWW: a file written while the watch registers its paths is in the
// collection after the refresh that the arm asks for. The registration here
// reaches the operating system not at all, so no event can bring the file in.
#[test]
fn a_change_during_the_arm_is_caught_by_one_more_refresh() {
    let written = Arc::new(AtomicBool::new(false));
    let marker = Arc::clone(&written);
    let watcher = DocumentsWatcher::with_hooks(
        Duration::from_secs(3600),
        Box::new(move |_, path, _| {
            if !marker.swap(true, Ordering::SeqCst) {
                let file = path.join("a/b/c/during.md");
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, "during").unwrap();
            }
            Ok(())
        }),
        false,
    );
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_quietly("refs");
    assert!(written.load(Ordering::SeqCst), "the arm ran");
    t.wait_for_document("during.md");
    t.settle();
    assert!(t.watcher().is_armed());
    t.close();
}

// DCL-FR-HWLW: an error report runs one refresh and makes the watch degraded;
// the watch stays armed. After the close, a report changes nothing.
#[test]
fn an_error_report_refreshes_and_degrades_the_watch() {
    let watcher =
        DocumentsWatcher::with_hooks(Duration::from_secs(3600), Box::new(|_, _, _| Ok(())), false);
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_quietly("refs");
    t.settle();
    assert!(!t.watcher().is_degraded());

    t.write("refs/lost/missed.md", "missed");
    lifecycle::on_watch_report(&t.handle(), WatchReport::Failed("changes_lost"));
    t.wait_for_document("missed.md");
    assert!(t.watcher().is_degraded());
    assert!(t.watcher().is_armed());
    let page =
        crate::logging::BUFFER.query(&crate::logging::LogFilter::default(), None, 100_000).unwrap();
    let records: Vec<_> =
        page.records.iter().filter(|r| r.message == "documents watch reported an error").collect();
    assert_eq!(records.len(), 1, "one WARN record for the report");
    assert_eq!(records[0].level, LogLevel::Warn);
    assert_eq!(records[0].fields.get("cause"), Some(&serde_json::json!("changes_lost")));

    t.close();
    let watcher = t.watcher();
    wait_until("the timer ends", || !watcher.timer_running.load(Ordering::SeqCst));
    lifecycle::on_watch_report(&t.handle(), WatchReport::Failed("io"));
    assert!(!watcher.is_degraded(), "a report after the close changes nothing");
    assert!(!watcher.timer_running.load(Ordering::SeqCst));
}

// DCL-FR-WABP: a watch that cannot register its path is degraded, and the timer
// refreshes it, so a new file still enters. When the path can be registered
// again, an arm of the timer ends the degraded state and the timer.
#[test]
fn a_degraded_watch_refreshes_on_a_timer_until_it_is_healthy() {
    let registrable = Arc::new(AtomicBool::new(false));
    let gate = Arc::clone(&registrable);
    let watcher = DocumentsWatcher::with_hooks(
        Duration::from_millis(50),
        Box::new(move |_, _, _| if gate.load(Ordering::SeqCst) { Ok(()) } else { Err("io") }),
        false,
    );
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_quietly("refs");
    assert!(t.watcher().is_degraded());
    assert!(!t.watcher().is_armed());

    t.write("refs/a/b/timer.md", "timer");
    t.wait_for_document("timer.md");

    registrable.store(true, Ordering::SeqCst);
    let watcher = t.watcher();
    wait_until("a healthy watch", || !watcher.is_degraded() && watcher.is_armed());
    wait_until("the timer ends", || !watcher.timer_running.load(Ordering::SeqCst));
    t.close();
}

// DCL-FR-WABP, DCL-FR-XHSJ: a close ends the timer at once, and a healthy watch
// runs none.
#[test]
fn a_close_ends_the_degraded_timer() {
    let watcher = DocumentsWatcher::with_hooks(
        Duration::from_secs(3600),
        Box::new(|_, _, _| Err("not_found")),
        false,
    );
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_quietly("refs");
    let watcher = t.watcher();
    wait_until("the timer starts", || watcher.timer_running.load(Ordering::SeqCst));
    t.close();
    wait_until("the timer ends", || !watcher.timer_running.load(Ordering::SeqCst));
    assert!(!watcher.is_degraded());

    let healthy = App::new();
    healthy.write("refs/top.md", "top");
    healthy.open_folder("refs");
    assert!(!healthy.watcher().is_degraded());
    assert!(!healthy.watcher().timer_running.load(Ordering::SeqCst));
    healthy.close();
}

// DCL-FR-UHWJ: where the platform does not watch new folders itself, the
// refresh registers the topmost new folder, and a folder it cannot register
// makes the watch degraded.
#[test]
fn a_refresh_registers_the_new_folders() {
    let calls: Arc<Mutex<Vec<(PathBuf, bool)>>> = Arc::default();
    let seen = Arc::clone(&calls);
    let watcher = DocumentsWatcher::with_hooks(
        Duration::from_secs(3600),
        Box::new(move |_, path, recursive| {
            seen.lock().unwrap().push((path.to_path_buf(), recursive));
            if path.ends_with("bad") {
                Err("watch_limit")
            } else {
                Ok(())
            }
        }),
        true,
    );
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_quietly("refs");
    t.settle();
    assert!(t.watcher().covered_folders().contains(&t.folder("refs").path));
    calls.lock().unwrap().clear();

    t.write("refs/a/b/c/x.md", "x");
    lifecycle::run_refresh(&t.handle());
    t.settle();
    let registered = std::mem::take(&mut *calls.lock().unwrap());
    assert_eq!(registered, [(t.root.join("refs/a"), true)], "the topmost new folder only");
    assert!(t.watcher().covered_folders().contains(&t.folder("refs/a/b/c").path));
    assert!(!t.watcher().is_degraded());

    std::fs::create_dir_all(t.root.join("refs/bad")).unwrap();
    lifecycle::run_refresh(&t.handle());
    t.settle();
    assert!(t.watcher().is_degraded());
    t.close();
}

// DCL-FR-NUGE: a folder source that is not there yet is watched through its
// parent, and its documents enter when it appears.
#[test]
fn an_unavailable_folder_source_enters_when_it_appears() {
    let t = App::new();
    std::fs::create_dir_all(t.root.join("refs")).unwrap();
    t.open_folder("refs/later");
    let unavailable = |t: &App| {
        t.app.state::<DocumentsCollection>().snapshot().unwrap().sources[0].status
            == Availability::Unavailable
    };
    assert!(unavailable(&t));
    assert!(t.watcher().is_armed(), "the parent is watched");

    t.write("refs/later/new.md", "new");
    t.wait_for_document("new.md");
    assert!(!unavailable(&t));
    t.close();
}

// DCL-FR-NUGE: a source below folders that are not there yet is watched
// through the nearest parent that is, and the watch moves nearer as the folders
// appear.
#[test]
fn a_fallback_follows_the_folders_as_they_appear() {
    let t = App::new();
    std::fs::create_dir_all(t.root.join("refs")).unwrap();
    t.open_folder("refs/a/b/later");
    let watcher = t.watcher();
    let at = || watcher.fallback_paths().get(&t.root.join("refs/a/b")).cloned();
    assert_eq!(at(), Some(t.root.join("refs")));

    std::fs::create_dir(t.root.join("refs/a")).unwrap();
    wait_until("the watch moves to refs/a", || at() == Some(t.root.join("refs/a")));
    std::fs::create_dir(t.root.join("refs/a/b")).unwrap();
    wait_until("the watch moves to refs/a/b", || at() == Some(t.root.join("refs/a/b")));
    t.write("refs/a/b/later/new.md", "new");
    t.wait_for_document("new.md");
    t.close();
}

// DCL-FR-ZYQC: the registration the hooks fall back to is the one of the
// operating system, so a hooked watcher can also watch for real.
#[test]
fn the_operating_system_registration_watches_a_folder() {
    let watcher =
        DocumentsWatcher::with_hooks(Duration::from_secs(3600), Box::new(register_with_os), false);
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_folder("refs");
    t.write("refs/x/y/real.md", "real");
    t.wait_for_document("real.md");
    t.close();
}

// DCL-FR-ZZWW, DCL-FR-UHWJ: a file written while the refresh registers a new
// folder is in the collection after the refresh that the registration asks
// for. The registration reaches the operating system not at all, so no event
// can bring the file in.
#[test]
fn a_change_during_a_folder_registration_is_caught_by_one_more_refresh() {
    let watcher = DocumentsWatcher::with_hooks(
        Duration::from_secs(3600),
        Box::new(|_, path, _| {
            if path.ends_with("refs/a") {
                std::fs::write(path.join("late.md"), "late").unwrap();
            }
            Ok(())
        }),
        true,
    );
    let t = App::with_watcher(watcher);
    t.write("refs/top.md", "top");
    t.open_quietly("refs");
    t.settle();
    t.write("refs/a/first.md", "first");
    lifecycle::run_refresh(&t.handle());
    t.wait_for_document("late.md");
    t.close();
}

// DCL-FR-ZZWW, DCL-FR-NUGE: a source that appears while the fallback moves
// nearer to it is in the collection after the refresh that the move asks for.
// The registration reaches the operating system not at all.
#[test]
fn a_change_during_a_fallback_move_is_caught_by_one_more_refresh() {
    let watcher = DocumentsWatcher::with_hooks(
        Duration::from_secs(3600),
        Box::new(|_, path, _| {
            if !path.is_dir() {
                return Err("not_found");
            }
            if path.ends_with("refs/a/b") {
                let later = path.join("later");
                std::fs::create_dir_all(&later).unwrap();
                std::fs::write(later.join("new.md"), "new").unwrap();
            }
            Ok(())
        }),
        false,
    );
    let t = App::with_watcher(watcher);
    std::fs::create_dir_all(t.root.join("refs")).unwrap();
    t.open_quietly("refs/a/b/later");
    t.settle();
    assert_eq!(
        t.watcher().fallback_paths().get(&t.root.join("refs/a/b")),
        Some(&t.root.join("refs"))
    );
    std::fs::create_dir_all(t.root.join("refs/a/b")).unwrap();
    lifecycle::run_refresh(&t.handle());
    t.wait_for_document("new.md");
    t.close();
}
