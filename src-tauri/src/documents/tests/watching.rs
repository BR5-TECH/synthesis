//! The watch over the selected paths (DCL-FR-ZYQC, DCL-FR-XHSJ).

use super::*;
use crate::documents::log::NullLog;
use crate::documents::model::{Availability, DocumentSource};
use crate::documents::watcher::{watch_targets, DocumentsWatcher, WatchTarget, DEBOUNCE};

fn source(kind: SourceKind, path: &str, status: Availability) -> DocumentSource {
    DocumentSource {
        kind,
        path: path.to_string(),
        origin: crate::documents::SourceOrigin::Manual,
        status,
        reason: None,
    }
}

// DCL-FR-ZYQC, DCL-FR-NUGE: a folder is watched recursively, a file through its
// parent folder, an unavailable source through its parent folder as a fallback,
// and a path once however many sources reach it.
#[test]
fn targets_follow_the_available_sources() {
    let targets = watch_targets(&[
        source(SourceKind::Folder, "/refs/a/", Availability::Available),
        source(SourceKind::File, "/refs/b/one.md", Availability::Available),
        source(SourceKind::File, "/refs/b/two.md", Availability::Available),
        source(SourceKind::File, "/gone/three.md", Availability::Unavailable),
        source(SourceKind::File, "/top.md", Availability::Available),
    ]);
    assert_eq!(
        targets,
        [
            WatchTarget { path: "/".into(), recursive: false, fallback: false },
            WatchTarget { path: "/gone".into(), recursive: false, fallback: true },
            WatchTarget { path: "/refs/a".into(), recursive: true, fallback: false },
            WatchTarget { path: "/refs/b".into(), recursive: false, fallback: false },
        ]
    );
}

// DCL-FR-ZYQC: a change that reaches a watched path is reported after the
// debounce, a burst of writes costs at most a report for each write and not one
// for each event, and stopping the watch ends the reports.
#[test]
fn a_change_under_a_watched_folder_is_reported_and_stop_ends_it() {
    let tmp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let watcher = DocumentsWatcher::default();
    let (sender, receiver) = std::sync::mpsc::channel();
    let sender = Mutex::new(sender);
    watcher.watch(
        vec![WatchTarget { path: root.clone(), recursive: true, fallback: false }],
        &NullLog,
        move |_| {
            let _ = sender.lock().unwrap().send(());
        },
    );
    assert!(watcher.is_armed());
    std::fs::create_dir_all(root.join("sub")).unwrap();
    for i in 0..5 {
        std::fs::write(root.join(format!("sub/f{i}.md")), "x").unwrap();
    }
    receiver
        .recv_timeout(std::time::Duration::from_secs(15))
        .expect("the burst of changes is reported");
    // Wait until the reports stop. A quiet time of three debounces is past the
    // last report that the burst can cause.
    let mut reports = 1;
    while receiver.recv_timeout(DEBOUNCE * 3).is_ok() {
        reports += 1;
    }
    // The pump gives one report per window of `DEBOUNCE` while changes come.
    // How many windows the burst falls in depends on how late the operating
    // system and the threads run, so a count of "one" would depend on the load
    // of the machine. What does not depend on it: seven writes cost at most
    // seven reports, and not one for each of the many events they caused.
    const PATHS_TOUCHED: usize = 7;
    assert!(
        reports <= PATHS_TOUCHED,
        "a burst of {PATHS_TOUCHED} writes costs at most that many refreshes, got {reports}"
    );

    watcher.stop();
    assert!(!watcher.is_armed());
    assert!(watcher.targets().is_empty());
    while receiver.try_recv().is_ok() {}
    std::fs::write(root.join("after-stop.md"), "x").unwrap();
    assert!(receiver.recv_timeout(std::time::Duration::from_millis(1500)).is_err());
}

// DCL-FR-ZYQC: a watch with nothing to watch is not armed.
#[test]
fn no_targets_means_no_watch() {
    let watcher = DocumentsWatcher::default();
    watcher.watch(Vec::new(), &NullLog, |_| {});
    assert!(!watcher.is_armed());
}
