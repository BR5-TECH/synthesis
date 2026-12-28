//! Scheduling a housekeeping pass off the path that triggered it.

use super::*;
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;

// ---------------------------------------------------------------------------
// Scheduling (DAS-FR-15, DAS-FR-19)
// ---------------------------------------------------------------------------

/// DAS-FR-15 / DAS-FR-19: schedule one housekeeping pass over one task and
/// return the acknowledgement at once, before the pass has read anything.
///
/// The pass runs asynchronously and off the path that triggered it: it blocks no
/// keystroke, no prompt render, no project open or close, and no task open or
/// close. It owns the `RootFs` it was scheduled with rather than reading one
/// when it runs, which is what lets a close-triggered pass address material that
/// still resolves after the project's storage context has been released (per
/// `PST-project-storage.md` PST-FR-30).
pub fn schedule_task_sweep<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    sweeper: &TaskAssetSweeper,
    root: fs::RootFs,
    task_id: &str,
    locked: bool,
) -> TaskAssetSweepScheduled {
    let (answer, run_now) = sweeper.claim(task_id);
    if !run_now {
        log_debug(
            app,
            &BUFFER,
            &[Domain::Backend],
            "task asset sweep coalesced",
            log_fields! { "draftId" => task_id },
        );
        return answer;
    }
    let app = app.clone();
    let task = task_id.to_string();
    // The worker reaches the shared state through the app handle rather than
    // borrowing it from here, so the thread outlives this call and the caller
    // returns without waiting on anything.
    crate::project_scope::context::thread_spawn(move || {
        run_sweep_worker(app, root, task, locked);
    });
    answer
}

/// The body of one scheduled worker: run the pass, then run it again while a
/// further request arrived while it was running (DAS-FR-15).
pub(super) fn run_sweep_worker<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    root: fs::RootFs,
    task_id: String,
    locked: bool,
) {
    let Some(sweeper) = app.try_project_store::<TaskAssetSweeper>() else {
        return;
    };
    let cancelled = sweeper.shutdown.clone();
    // DAS-FR-15 / DAS-FR-21: the task leaves the running set however this
    // thread ends. A pass that panicked part-way through would otherwise leave
    // the task marked running for the life of the process, and every later
    // request would be coalesced into a pass that is not there — while
    // `sweep_task_assets` went on answering `scheduled` true, which is exactly
    // the "reports success for work it did not do" DAS-FR-27 forbids. A guard
    // that runs on unwind is what makes the next trigger able to run the pass
    // again (DAS-FR-20).
    struct Running<'a>(&'a TaskAssetSweeper, &'a str);
    impl Drop for Running<'_> {
        fn drop(&mut self) {
            self.0.finish(self.1);
        }
    }
    let _running = Running(&sweeper, &task_id);
    while sweeper.take(&task_id) {
        // DAS-FR-14: the registry itself, asked per candidate, rather than a
        // snapshot of it taken when the pass began.
        let held = |name: &str| sweeper.is_held(&task_id, name);
        let sweep = sweep_task_impl(&root, &task_id, locked, &held, &cancelled);
        report_sweep(&app, &task_id, &sweep);
    }
}

/// DAS-FR-12 / DAS-FR-21: the tally reaches the log and reaches no command
/// return value and no event.
///
/// A pass that decided everything is a milestone of normal operation; one that
/// did not is worth knowing about, and is reported at `WARN` and through no
/// other route — routine cleanup raises no blocking error, opens no dialog, and
/// puts nothing in front of the author.
pub(super) fn report_sweep<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    task_id: &str,
    sweep: &TaskAssetSweep,
) {
    let fields = log_fields! {
        "draftId" => task_id,
        "scanned" => sweep.scanned,
        "removed" => sweep.removed,
        "retained" => sweep.retained,
        "failed" => sweep.failed,
        "complete" => sweep.complete,
    };
    if sweep.complete {
        log_info(app, &BUFFER, &[Domain::Backend], "task asset sweep", fields);
    } else {
        log_warn(app, &BUFFER, &[Domain::Backend], "task asset sweep incomplete", fields);
    }
}

/// DAS-FR-20: begin abandoning whatever housekeeping is still running, because
/// the application is quitting.
///
/// Signalling rather than waiting: the pass checks between candidates and stops
/// where it stands, so a quit is never held on a directory walk, and the tally
/// it records carries `complete` false — nothing reports a completed sweep for
/// work it did not complete.
pub fn begin_shutdown<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(sweeper) = app.try_project_store::<TaskAssetSweeper>() {
        sweeper.begin_shutdown();
    }
}

/// DAS-FR-19: the **application-start** trigger — one pass over every task of
/// the active worktree, once, after the active project has been loaded.
///
/// Distinct from the project-open trigger beside it and taken at most once for
/// the life of the process. Where the two coincide — the usual case, the shell
/// reopening the last project at launch — the second request is coalesced into
/// the first (DAS-FR-15) rather than running a duplicate pass.
pub fn sweep_at_application_start<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(sweeper) = app.try_project_store::<TaskAssetSweeper>() else {
        return;
    };
    if sweeper.started.swap(true, Ordering::SeqCst) {
        return;
    }
    log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "task asset housekeeping at application start",
        log_fields! {},
    );
    sweep_project_task_assets(app);
}

/// DAS-FR-12 / DAS-FR-19: one pass over **every** task of the active worktree,
/// on the terms one pass over one task runs.
///
/// What the application-start and project-lifecycle triggers schedule (per
/// `PST-project-storage.md` PST-FR-30). Each task gets its own pass and its own
/// tally, so one task whose prompt cannot be read costs the others nothing.
pub fn sweep_project_task_assets<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let Some(project) = app.open_project_state() else {
        return;
    };
    let Ok(root) = project.require_synthesis_root() else {
        return;
    };
    let Some(sweeper) = app.try_project_store::<TaskAssetSweeper>() else {
        return;
    };
    let hierarchy = crate::tasks::list_tasks_impl(&root);
    log_debug(
        app,
        &BUFFER,
        &[Domain::Backend],
        "task asset housekeeping scheduled for project",
        log_fields! { "tasks" => hierarchy.tasks.len() },
    );
    for summary in &hierarchy.tasks {
        let locked = summary.graduation.as_ref().is_some_and(|g| g.locked || g.graduated);
        schedule_task_sweep(app, &sweeper, root.clone(), &summary.id, locked);
    }
}
