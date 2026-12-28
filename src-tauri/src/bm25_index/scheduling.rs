//! Pass scopes and pass scheduling (BMI-FR-12, BMI-FR-15 to BMI-FR-21).

use crate::project_scope::ProjectStores;

use super::{Bm25Indexer, IndexId, COALESCE_WINDOW};

/// Which parts of the index set a pass reconciles.
///
/// A task save has no bearing on the artifact indexes, a tree change none on
/// the tasks index, and a note write none on either, so a trigger names the
/// part it dirtied and a pass reads only that. Nothing dirties more than one: a
/// graduation writes into the project through its own targeted operation and
/// leaves the task where it is, so the published files arrive on the watcher's
/// report like any other project write (BMI-FR-20).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PassScope {
    pub artifacts: bool,
    pub tasks: bool,
    /// BMI-FR-29: the `notes` index, dirtied by the channel of NTC-FR-24 and by
    /// nothing else. Notes travel that channel rather than the project watcher,
    /// because `.synthesis/notes/` is outside what the scan surfaces
    /// (ASC-FR-09).
    pub notes: bool,
    /// BMI-FR-MWNQ: the `documents` index, dirtied by the channel of
    /// `DCL-documents-collection.md` DCL-FR-QGLH. Selected documents lie
    /// outside the project, so no project watcher reports them.
    pub documents: bool,
}

impl PassScope {
    pub const ALL: PassScope =
        PassScope { artifacts: true, tasks: true, notes: true, documents: true };
    pub const ARTIFACTS: PassScope =
        PassScope { artifacts: true, tasks: false, notes: false, documents: false };
    pub const TASKS: PassScope =
        PassScope { artifacts: false, tasks: true, notes: false, documents: false };
    pub const NOTES: PassScope =
        PassScope { artifacts: false, tasks: false, notes: true, documents: false };
    pub const DOCUMENTS: PassScope =
        PassScope { artifacts: false, tasks: false, notes: false, documents: true };

    pub(super) fn merge(self, other: PassScope) -> PassScope {
        PassScope {
            artifacts: self.artifacts || other.artifacts,
            tasks: self.tasks || other.tasks,
            notes: self.notes || other.notes,
            documents: self.documents || other.documents,
        }
    }

    pub(super) fn is_empty(self) -> bool {
        !self.artifacts && !self.tasks && !self.notes && !self.documents
    }

    pub(super) fn covers(self, index: IndexId) -> bool {
        match index {
            // DSL-FR-19: every pass re-enumerates all five skill folders in
            // full whatever triggered it, so the skills index is always in
            // scope. That is what makes the registry converge on what is on
            // disk rather than on the sequence of events that reached it — and
            // it is why no trigger has to know it touched a skill.
            IndexId::Skills => true,
            IndexId::Tasks => self.tasks,
            IndexId::Notes => self.notes,
            IndexId::Documents => self.documents,
            _ => self.artifacts,
        }
    }
}

/// BMI-FR-12 / BMI-FR-21: ask for a pass covering `scope`.
///
/// Returns immediately. A burst of requests collapses into one pass: the first
/// starts a thread that waits out the coalescing window before reading the
/// accumulated scope, and a request that lands while a pass is running is
/// served by one more pass after it rather than by a thread of its own.
pub fn request_pass<R: tauri::Runtime>(app: &tauri::AppHandle<R>, scope: PassScope) {
    // `try_state` rather than `state`: a mock app in another module's test
    // manages only the stores that test needs, and a panic here would land on a
    // background thread where it takes down the process rather than the test.
    let Some(indexer) = app.try_project_store::<Bm25Indexer>() else {
        return;
    };
    if !enqueue(&indexer, scope) {
        return;
    }

    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        let Some(indexer) = app.try_project_store::<Bm25Indexer>() else {
            return;
        };
        run_scheduled(
            &indexer,
            || std::thread::sleep(COALESCE_WINDOW),
            |root, scope| {
                let generation = indexer.generation();
                indexer.run_pass(&app, root, scope, generation);
            },
        );
    });
}

/// BMI-FR-21: the body of the pass thread. It calls `wait` for the coalescing
/// window before each pass, then `run` once with the scope that accumulated,
/// until no request is pending.
///
/// `wait` and `run` are parameters so that the tests can send requests inside
/// the window or during a pass with no real-time wait.
pub(super) fn run_scheduled(
    indexer: &Bm25Indexer,
    mut wait: impl FnMut(),
    mut run: impl FnMut(&crate::fs::RootFs, PassScope),
) {
    loop {
        wait();
        let Some((root, scope)) = take_pass(indexer) else {
            return;
        };
        run(&root, scope);
        if !finish_pass(indexer) {
            return;
        }
    }
}

/// BMI-FR-21: add `scope` to the pending scope. Returns true when the caller
/// must start the pass thread, and false when a thread that is alive already
/// takes in this scope, or when nothing is mounted.
///
/// The three steps of the scheduler are separate from the thread so that the
/// tests can drive the coalescing with no real-time wait.
pub(super) fn enqueue(indexer: &Bm25Indexer, scope: PassScope) -> bool {
    let mut schedule = indexer.schedule();
    if schedule.root.is_none() {
        // Nothing is mounted; a pass would have no root to reconcile against.
        return false;
    }
    schedule.pending = schedule.pending.merge(scope);
    if schedule.scheduled {
        return false;
    }
    schedule.scheduled = true;
    true
}

/// BMI-FR-21: take the scope that accumulated during the coalescing window,
/// with the root to run it against. Returns `None`, and ends the thread, when
/// nothing is pending or nothing is mounted.
pub(super) fn take_pass(indexer: &Bm25Indexer) -> Option<(crate::fs::RootFs, PassScope)> {
    let mut schedule = indexer.schedule();
    let scope = std::mem::take(&mut schedule.pending);
    match (&schedule.root, scope.is_empty()) {
        (Some(root), false) => Some((root.clone(), scope)),
        _ => {
            schedule.scheduled = false;
            None
        }
    }
}

/// BMI-FR-21: a pass ended. Returns true when a request arrived during it, so
/// the thread runs one more pass, and false, which ends the thread, otherwise.
pub(super) fn finish_pass(indexer: &Bm25Indexer) -> bool {
    let mut schedule = indexer.schedule();
    if schedule.pending.is_empty() || schedule.root.is_none() {
        schedule.scheduled = false;
        return false;
    }
    true
}

/// DRS-FR-28 / BMI-FR-19: a task's file set or a task file's contents
/// changed.
///
/// Always the tasks half and only that half. A graduation is not an exception
/// (BMI-FR-20): it writes into the project through its own targeted operation
/// and leaves the task where it is, so the published files reach their artifact
/// index through the watcher's report of those paths like any other project
/// write, and this channel carries nothing about the project tree at all.
pub fn note_task_change<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    change: &crate::tasks::TaskChange,
) {
    let scope = scope_for_task_change(change);
    if let Some(indexer) = app.try_project_store::<Bm25Indexer>() {
        indexer.record_task_change(change);
    }
    request_pass(app, scope);
}

/// Which halves of the index set a task change dirties: the tasks half, and
/// never the artifact half (BMI-FR-20).
pub fn scope_for_task_change(_change: &crate::tasks::TaskChange) -> PassScope {
    PassScope::TASKS
}

/// NTC-FR-24 / BMI-FR-29: a note was created, had its `body` rewritten, or was
/// deleted.
///
/// Always the notes part and only that part. A change that leaves the body alone
/// never reaches here at all — moving a note between entities or to and from
/// project scope, following it through a correlated rename, leaving it
/// unresolved when a rename could not be followed, and setting or clearing its
/// reminder each surface nothing, none of them touching what is indexed.
///
/// Notes travel this channel rather than the project watcher because
/// `.synthesis/notes/` is outside what the scan surfaces (ASC-FR-09), so no
/// watcher reports a note file.
pub fn note_notes_change<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    change: &crate::notes::NoteChange,
) {
    let scope = scope_for_note_change(change);
    if let Some(indexer) = app.try_project_store::<Bm25Indexer>() {
        indexer.record_note_change(change);
    }
    request_pass(app, scope);
}

/// Which part of the index set a note change dirties: the notes part, and never
/// the artifact or tasks parts (BMI-FR-29).
///
/// Pure and separate from [`note_notes_change`] for the reason
/// [`scope_for_task_change`] is: `request_pass` returns before doing anything
/// when nothing is mounted, so the scope a channel chooses has no observable of
/// its own and would otherwise be assertable only by inspecting the code that
/// chooses it.
pub fn scope_for_note_change(_change: &crate::notes::NoteChange) -> PassScope {
    PassScope::NOTES
}
