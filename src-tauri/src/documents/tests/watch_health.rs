//! The health of the watch: error reports, failed registrations, the degraded
//! state, new folders, and the fallback of an unavailable source
//! (DCL-FR-HWLW, DCL-FR-UHWJ, DCL-FR-WABP, DCL-FR-NUGE, DCL-FR-ZYQC).
//!
//! The registration with the operating system is injected, so every test here
//! is deterministic and waits for no change on disk.

use std::collections::BTreeSet;
use std::sync::mpsc;
use std::time::Duration;

use notify_debouncer_mini::notify::{event::Flag, Event, EventKind};

use super::*;
use crate::documents::model::{Availability, DocumentSource};
use crate::documents::watch_pump::{pump, report_of};
use crate::documents::watcher::{watch_targets, DocumentsWatcher, WatchReport, WatchTarget};

fn target(path: &str, recursive: bool, fallback: bool) -> WatchTarget {
    WatchTarget { path: path.into(), recursive, fallback }
}

fn source(kind: SourceKind, path: &str, status: Availability) -> DocumentSource {
    DocumentSource {
        kind,
        path: path.to_string(),
        origin: crate::documents::SourceOrigin::Manual,
        status,
        reason: None,
    }
}

fn messages(log: &Recorder, level: LogLevel) -> Vec<String> {
    log.records().into_iter().filter(|r| r.0 == level).map(|r| r.1).collect()
}

/// The paths the injected registration accepts, and every call it got.
#[derive(Default)]
struct Disk {
    exists: Mutex<BTreeSet<PathBuf>>,
    calls: Mutex<Vec<(PathBuf, bool)>>,
    unregistered: Mutex<Vec<PathBuf>>,
}

impl Disk {
    fn with(paths: &[&str]) -> Disk {
        let disk = Disk::default();
        disk.exists.lock().unwrap().extend(paths.iter().map(PathBuf::from));
        disk
    }

    fn add(&self, path: &str) {
        self.exists.lock().unwrap().insert(path.into());
    }

    fn remove(&self, path: &str) {
        self.exists.lock().unwrap().remove(Path::new(path));
    }

    fn register(&self, path: &Path, recursive: bool) -> Result<(), &'static str> {
        self.calls.lock().unwrap().push((path.to_path_buf(), recursive));
        if self.exists.lock().unwrap().contains(path) {
            Ok(())
        } else {
            Err("not_found")
        }
    }

    fn calls(&self) -> Vec<(PathBuf, bool)> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }

    fn unregistered(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.unregistered.lock().unwrap())
    }
}

fn arm(watcher: &DocumentsWatcher, targets: Vec<WatchTarget>, disk: &Disk, log: &Recorder) {
    watcher.watch_with(targets, log, |_| {}, &|_, path, recursive| disk.register(path, recursive));
}

fn move_nearer(watcher: &DocumentsWatcher, revalidate: bool, disk: &Disk) -> bool {
    watcher.move_fallbacks_nearer_with(
        revalidate,
        &|_, path, recursive| disk.register(path, recursive),
        &|_, path| disk.unregistered.lock().unwrap().push(path.to_path_buf()),
    )
}

fn folders(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

// DCL-FR-ZYQC, DCL-FR-NUGE: an unavailable source is watched through its parent
// folder, as a fallback. A fallback that another target already reports for is
// dropped, and a path is registered in one mode only.
#[test]
fn fallback_targets_follow_the_unavailable_sources() {
    let available = Availability::Available;
    let gone = Availability::Unavailable;
    let cases: Vec<(Vec<DocumentSource>, Vec<WatchTarget>)> = vec![
        // The parent of an unavailable folder, not recursive.
        (vec![source(SourceKind::Folder, "/refs/later", gone)], vec![target("/refs", false, true)]),
        // Two unavailable sources with one parent give one target.
        (
            vec![
                source(SourceKind::File, "/refs/a.md", gone),
                source(SourceKind::Folder, "/refs/b", gone),
            ],
            vec![target("/refs", false, true)],
        ),
        // A file at the root falls back to the root.
        (vec![source(SourceKind::File, "/x.md", gone)], vec![target("/", false, true)]),
        // The same path as the parent of an available file: dropped.
        (
            vec![
                source(SourceKind::File, "/refs/a.md", available),
                source(SourceKind::File, "/refs/b.md", gone),
            ],
            vec![target("/refs", false, false)],
        ),
        // Below a recursive target: dropped.
        (
            vec![
                source(SourceKind::Folder, "/refs", available),
                source(SourceKind::Folder, "/refs/sub/gone", gone),
            ],
            vec![target("/refs", true, false)],
        ),
        // Next to a recursive target with a common prefix only: kept.
        (
            vec![
                source(SourceKind::Folder, "/refs/a", available),
                source(SourceKind::File, "/refs/ab/x.md", gone),
            ],
            vec![target("/refs/a", true, false), target("/refs/ab", false, true)],
        ),
        // Below a non-recursive target only: kept.
        (
            vec![
                source(SourceKind::File, "/refs/a.md", available),
                source(SourceKind::File, "/refs/sub/b.md", gone),
            ],
            vec![target("/refs", false, false), target("/refs/sub", false, true)],
        ),
    ];
    for (sources, expected) in cases {
        assert_eq!(watch_targets(&sources), expected, "for {sources:?}");
    }
}

// DCL-FR-ZYQC: a folder source and the parent of a file source on one path give
// one recursive registration, so the recursive mode is never replaced.
#[test]
fn one_path_is_registered_in_one_mode() {
    let targets = watch_targets(&[
        source(SourceKind::File, "/refs/a.md", Availability::Available),
        source(SourceKind::Folder, "/refs", Availability::Available),
    ]);
    assert_eq!(targets, vec![target("/refs", true, false)]);
}

// DCL-FR-HWLW: an error and a notice that changes were lost are failures; any
// other report is a change.
#[test]
fn a_lost_change_or_an_error_is_a_failed_report() {
    use notify_debouncer_mini::notify::{Error, ErrorKind};
    assert_eq!(report_of(&Err(Error::generic("overflow"))), WatchReport::Failed("generic"));
    assert_eq!(
        report_of(&Err(Error::new(ErrorKind::MaxFilesWatch).add_path("/secret".into()))),
        WatchReport::Failed("watch_limit"),
        "the cause is a fixed word and carries no path"
    );
    assert_eq!(report_of(&Err(Error::path_not_found())), WatchReport::Failed("not_found"));
    let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    assert_eq!(report_of(&Err(Error::io(denied))), WatchReport::Failed("permission_denied"));
    let rescan = Event::new(EventKind::Other).set_flag(Flag::Rescan);
    assert_eq!(report_of(&Ok(rescan)), WatchReport::Failed("changes_lost"));
    let change = Event::new(EventKind::Any).add_path("/refs/a.md".into());
    assert_eq!(report_of(&Ok(change)), WatchReport::Changed);
}

// DCL-FR-ZYQC, DCL-FR-HWLW: the reports of one window give one report, and a
// failure among them makes it a failure. The reports are queued before the
// pump starts, and a pump joins every report already queued, so the result does
// not depend on how fast the pump thread runs.
#[test]
fn a_burst_gives_one_report_and_a_failure_wins() {
    let burst = |reports: &[WatchReport]| -> Vec<WatchReport> {
        let (sender, receiver) = mpsc::channel();
        for report in reports {
            sender.send(*report).unwrap();
        }
        let (out_send, out) = mpsc::channel();
        let pump_thread = std::thread::spawn(move || {
            pump(&receiver, Duration::from_millis(10), &|report| {
                let _ = out_send.send(report);
            })
        });
        let first = out.recv_timeout(Duration::from_secs(30)).expect("one report");
        drop(sender);
        pump_thread.join().unwrap();
        let mut all = vec![first];
        all.extend(out.try_iter());
        all
    };
    let changed = WatchReport::Changed;
    let failed = WatchReport::Failed("changes_lost");
    assert_eq!(burst(&[changed; 5]), [changed]);
    assert_eq!(burst(&[changed, failed, changed]), [failed]);
}

// DCL-FR-WABP: a path that cannot be registered makes the watch degraded, with
// one `WARN` record on entry, and no record names a path.
#[test]
fn a_failed_registration_makes_the_watch_degraded() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/refs/a"]);
    arm(
        &watcher,
        vec![target("/refs/a", true, false), target("/refs/b", true, false)],
        &disk,
        &log,
    );
    assert!(watcher.is_armed(), "the path that registered is watched");
    assert!(watcher.is_degraded());
    let warnings = messages(&log, LogLevel::Warn);
    assert_eq!(
        warnings,
        ["documents path could not be watched", "documents watch is degraded"],
        "one record for the path and one for the state"
    );

    arm(&watcher, vec![target("/refs/b", true, false)], &disk, &log);
    assert!(!watcher.is_armed(), "no path registered");
    assert!(watcher.is_degraded());
    assert_eq!(
        messages(&log, LogLevel::Warn)
            .iter()
            .filter(|m| *m == "documents watch is degraded")
            .count(),
        1,
        "a watch that stays degraded records no second entry"
    );
    assert!(!log.everything().contains("/refs"), "no record names a path");
}

// DCL-FR-WABP: an arm that registers every path ends the degraded state, with
// one `INFO` record, and wakes the timer so it can end.
#[test]
fn a_clean_arm_ends_the_degraded_state() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/refs"]);
    watcher.note_degraded(&log);
    let epoch = watcher.timer_epoch();
    arm(&watcher, vec![target("/refs", true, false)], &disk, &log);
    assert!(!watcher.is_degraded());
    assert_eq!(messages(&log, LogLevel::Info), ["documents watch is healthy again"]);
    assert_eq!(watcher.timer_epoch(), epoch + 1);

    arm(&watcher, Vec::new(), &disk, &log);
    assert_eq!(messages(&log, LogLevel::Info).len(), 1, "a clean watch records nothing more");
}

// DCL-FR-WABP, DCL-FR-XHSJ: a stop that comes while the paths are registered
// leaves no degraded state behind, also when every registration failed.
#[test]
fn a_stop_during_a_failed_arm_leaves_no_degraded_state() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    watcher.watch_with(vec![target("/refs", true, false)], &log, |_| {}, &|_, _, _| {
        watcher.stop();
        Err("not_found")
    });
    assert!(!watcher.is_armed());
    assert!(!watcher.is_degraded());
}

// DCL-FR-WABP: the timer waits one interval, and a stop ends the wait at once.
#[test]
fn the_degraded_timer_waits_and_a_stop_wakes_it() {
    let short = DocumentsWatcher::with_degraded_interval(Duration::from_millis(1));
    assert!(short.wait_interval(short.timer_epoch()), "a full interval passed");
    assert!(!short.wait_interval(short.timer_epoch() + 1), "a stale epoch ends at once");

    let long = DocumentsWatcher::with_degraded_interval(Duration::from_secs(3600));
    let epoch = long.timer_epoch();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| long.wait_interval(epoch));
        // The stop may come before or during the wait; either way it ends it.
        long.stop();
        assert!(!waiting.join().unwrap(), "the stop ended the wait");
    });
}

// DCL-FR-WABP: a re-arm is asked for once, and a stop clears the request and the
// degraded state.
#[test]
fn a_rearm_request_is_taken_once_and_a_stop_clears_the_state() {
    let watcher = DocumentsWatcher::default();
    watcher.request_rearm();
    assert!(watcher.take_rearm_request());
    assert!(!watcher.take_rearm_request());
    watcher.request_rearm();
    watcher.note_degraded(&Recorder::default());
    let epoch = watcher.timer_epoch();
    watcher.stop();
    assert!(!watcher.take_rearm_request());
    assert!(!watcher.is_degraded());
    assert!(watcher.timer_epoch() > epoch);
}

// DCL-FR-UHWJ: only the topmost new folders are registered, recursively, and
// the folders are remembered as covered.
#[test]
fn only_the_topmost_new_folders_are_registered() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/s", "/s/a", "/s/ab", "/s/d"]);
    arm(&watcher, vec![target("/s", true, false)], &disk, &log);
    watcher.set_covered_folders(folders(&["/s"]));
    disk.calls();

    let found = folders(&["/s", "/s/a", "/s/a/b", "/s/a/b/c", "/s/d", "/s/ab"]);
    let outcome = watcher.register_new_folders_with(&found, &log, true, &|_, path, recursive| {
        disk.register(path, recursive)
    });
    assert_eq!(outcome, Some(true));
    let calls: BTreeSet<(PathBuf, bool)> = disk.calls().into_iter().collect();
    let expected: BTreeSet<(PathBuf, bool)> =
        ["/s/a", "/s/ab", "/s/d"].into_iter().map(|p| (PathBuf::from(p), true)).collect();
    assert_eq!(calls, expected);
    assert_eq!(watcher.covered_folders(), found);
    assert!(!watcher.is_degraded());
}

// DCL-FR-UHWJ, DCL-FR-WABP: a folder that cannot be registered makes the watch
// degraded, with a `WARN` record that counts the folders and names none.
#[test]
fn a_new_folder_that_cannot_be_registered_makes_the_watch_degraded() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/s", "/s/a"]);
    arm(&watcher, vec![target("/s", true, false)], &disk, &log);
    watcher.set_covered_folders(folders(&["/s"]));
    let outcome = watcher.register_new_folders_with(
        &folders(&["/s", "/s/a", "/s/b"]),
        &log,
        true,
        &|_, p, r| disk.register(p, r),
    );
    assert_eq!(outcome, Some(false));
    assert!(watcher.is_degraded());
    let record = log
        .records()
        .into_iter()
        .find(|r| r.1 == "documents folders could not be watched")
        .expect("the failure is recorded");
    assert_eq!(record.2.get("folders"), Some(&serde_json::json!(1)));
    assert!(!log.everything().contains("/s/b"));
}

// DCL-FR-UHWJ: no new folder, a platform that covers new folders itself, or no
// armed watch: nothing is registered.
#[test]
fn nothing_is_registered_when_nothing_is_new() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/s", "/s/a", "/s/b"]);
    let found = folders(&["/s", "/s/a"]);
    let register = |_: &mut _, p: &Path, r: bool| disk.register(p, r);

    assert_eq!(watcher.register_new_folders_with(&found, &log, true, &register), None);
    assert!(watcher.covered_folders().is_empty(), "no watch, so nothing is covered");

    arm(&watcher, vec![target("/s", true, false)], &disk, &log);
    watcher.set_covered_folders(found.clone());
    disk.calls();
    assert_eq!(watcher.register_new_folders_with(&found, &log, true, &register), None);

    let more = folders(&["/s", "/s/a", "/s/b"]);
    assert_eq!(watcher.register_new_folders_with(&more, &log, false, &register), None);
    assert_eq!(watcher.covered_folders(), more, "the covered set follows the walk");
    assert!(disk.calls().is_empty());

    // A folder that left and came back is new again.
    watcher.register_new_folders_with(&found, &log, true, &register);
    assert_eq!(watcher.register_new_folders_with(&more, &log, true, &register), Some(true));
    assert_eq!(disk.calls(), [(PathBuf::from("/s/b"), true)]);
}

// DCL-FR-NUGE: a fallback is registered at the nearest parent that can be, and
// that arm is clean.
#[test]
fn a_fallback_climbs_to_the_nearest_parent() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/x"]);
    arm(&watcher, vec![target("/x/m/n", false, true)], &disk, &log);
    assert!(watcher.is_armed());
    assert!(!watcher.is_degraded());
    assert_eq!(watcher.fallback_paths().get(Path::new("/x/m/n")), Some(&PathBuf::from("/x")));
    assert!(disk.calls().iter().all(|(_, recursive)| !recursive), "never recursive");
}

// DCL-FR-NUGE: when a nearer parent appears, the fallback moves to it and the
// old path is released; with nothing nearer, nothing moves.
#[test]
fn a_fallback_moves_nearer_when_a_parent_appears() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/x"]);
    arm(&watcher, vec![target("/x/m/n", false, true)], &disk, &log);
    disk.calls();

    assert!(!move_nearer(&watcher, false, &disk), "nothing nearer exists");
    assert!(disk.calls().iter().all(|(path, _)| path != Path::new("/x")));

    disk.add("/x/m");
    assert!(move_nearer(&watcher, false, &disk));
    assert_eq!(watcher.fallback_paths().get(Path::new("/x/m/n")), Some(&PathBuf::from("/x/m")));
    assert_eq!(disk.unregistered(), [PathBuf::from("/x")]);
    assert!(!move_nearer(&watcher, false, &disk), "a second call moves nothing");
    assert!(disk.unregistered().is_empty());
}

// DCL-FR-NUGE: a path that another target needs stays registered when a
// fallback moves away from it.
#[test]
fn a_shared_path_stays_registered() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/x"]);
    arm(
        &watcher,
        vec![target("/x/a/one", false, true), target("/x/b/two", false, true)],
        &disk,
        &log,
    );
    disk.add("/x/a");
    assert!(move_nearer(&watcher, false, &disk));
    assert!(disk.unregistered().is_empty(), "the other fallback still uses /x");
    disk.add("/x/b");
    assert!(move_nearer(&watcher, false, &disk));
    assert_eq!(disk.unregistered(), [PathBuf::from("/x")]);
}

// DCL-FR-NUGE, DCL-FR-UHWJ: where a deleted folder loses its watch, a fallback
// whose folder was deleted moves up to the nearest parent that is there.
#[test]
fn a_fallback_moves_up_when_its_folder_is_deleted() {
    let log = Recorder::default();
    let watcher = DocumentsWatcher::default();
    let disk = Disk::with(&["/x", "/x/m"]);
    arm(&watcher, vec![target("/x/m/n", false, true)], &disk, &log);
    assert_eq!(watcher.fallback_paths().get(Path::new("/x/m/n")), Some(&PathBuf::from("/x/m")));

    disk.remove("/x/m");
    assert!(!move_nearer(&watcher, false, &disk), "a platform that keeps the watch checks nothing");
    assert!(move_nearer(&watcher, true, &disk));
    assert_eq!(watcher.fallback_paths().get(Path::new("/x/m/n")), Some(&PathBuf::from("/x")));
}
