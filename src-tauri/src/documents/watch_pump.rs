//! The operating system watch of the Documents collection, and the pump that
//! turns its raw reports into at most one report per window
//! (DCL-FR-ZYQC, DCL-FR-HWLW).
//!
//! A debouncer that groups reports by path drops a report that names no path.
//! The notice that changes were lost (an inotify queue overflow) is such a
//! report, so the pump reads the raw reports itself and needs no path.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use notify_debouncer_mini::notify::{self, ErrorKind, Event, RecommendedWatcher};

use super::watcher::WatchReport;

/// DCL-FR-HWLW: what one raw report of the operating system says. An error,
/// and a notice that changes were lost, both mean the watch can have missed a
/// change.
pub fn report_of(raw: &notify::Result<Event>) -> WatchReport {
    match raw {
        Err(error) => WatchReport::Failed(cause_of(error)),
        Ok(event) if event.need_rescan() => WatchReport::Failed("changes_lost"),
        Ok(_) => WatchReport::Changed,
    }
}

/// A fixed word for the cause of a watch error, for a log record. The error
/// itself can name a path, so it is never logged (DCL-FR-TAGV).
pub fn cause_of(error: &notify::Error) -> &'static str {
    match &error.kind {
        ErrorKind::MaxFilesWatch => "watch_limit",
        ErrorKind::PathNotFound => "not_found",
        ErrorKind::WatchNotFound => "watch_not_found",
        ErrorKind::InvalidConfig(_) => "invalid_config",
        ErrorKind::Io(io) => match io.kind() {
            std::io::ErrorKind::NotFound => "not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "io",
        },
        ErrorKind::Generic(_) => "generic",
    }
}

/// Start a watch with nothing registered yet. Its reports reach `on_report` on a
/// thread of their own, at most once per `window`. The thread ends when the
/// watch is dropped.
pub fn start(
    window: Duration,
    on_report: impl Fn(WatchReport) + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    let (sender, receiver) = mpsc::channel::<WatchReport>();
    let watcher = notify::recommended_watcher(move |raw: notify::Result<Event>| {
        let _ = sender.send(report_of(&raw));
    })?;
    crate::project_scope::context::thread_spawn(move || pump(&receiver, window, &on_report));
    Ok(watcher)
}

/// DCL-FR-ZYQC: collect the reports that arrive within `window` of the first
/// one, and give one report for them: the last failure when any of them
/// failed. The reports already queued when the window ends join it too, so a
/// late pump thread does not split them. A burst costs one refresh per window,
/// also while it goes on. It returns when the sender is dropped, and a report
/// still being collected then is dropped with the watch it came from.
pub(super) fn pump(
    receiver: &Receiver<WatchReport>,
    window: Duration,
    on_report: &dyn Fn(WatchReport),
) {
    while let Ok(first) = receiver.recv() {
        let mut report = first;
        let until = Instant::now() + window;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match receiver.recv_timeout(left) {
                Ok(failed @ WatchReport::Failed(_)) => report = failed,
                Ok(WatchReport::Changed) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        while let Ok(queued) = receiver.try_recv() {
            if let WatchReport::Failed(_) = queued {
                report = queued;
            }
        }
        on_report(report);
    }
}
