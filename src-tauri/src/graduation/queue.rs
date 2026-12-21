//! Reading a project's run order, and which run each queue starts next
//! (GRD-FR-VLFO, GRD-FR-EGWS, GRD-FR-ZVNO).

use super::*;
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;

/// GRD-FR-LGDV: every run the project has made, in the project's run order.
pub fn load_queue(fs: &fsa::FsAccess, base: &StoreBase, project_key: &str) -> GraduationQueue {
    let index = store::read_queue_index(fs, base, project_key);
    let runs = index
        .runs
        .iter()
        // A run whose record cannot be read is dropped from the answer rather
        // than failing the whole list: the records are written individually so
        // one unreadable file cannot take every other run with it.
        .filter_map(|entry| store::read_run_record(fs, base, &entry.run_id).ok())
        .collect();
    GraduationQueue { project_key: project_key.to_string(), runs }
}

/// GRD-FR-EGWS: the run a queue starts next.
///
/// The earliest member of that queue that is eligible. A member that is
/// working, waiting, blocked or terminal is passed over rather than waited for,
/// and passing one over moves nothing.
pub fn next_eligible<'a>(queue: &'a GraduationQueue, key: &str) -> Option<&'a GraduationRun> {
    eligible_members(queue, key).into_iter().next()
}

/// GRD-FR-BNTC: the run that holds a queue, wherever it stands in the order.
///
/// A run holds its queue from its first dispatch until it is `completed` or
/// `discarded`, so a run at rest holds it as a run at work does.
pub fn holder_of_queue<'a>(queue: &'a GraduationQueue, key: &str) -> Option<&'a GraduationRun> {
    queue.runs.iter().find(|run| run.queue_key() == key && run.holds_queue())
}

/// GRD-FR-EGWS: every member of a queue that may start, earliest first.
///
/// While a run holds the queue (GRD-FR-BNTC) the only member that may start is
/// the holder itself, and only where Continue or an answer returned it to
/// `queued`. The dispatcher walks the list and passes over a direct run whose
/// pinned branch is not checked out (GRD-FR-XRDY).
pub fn eligible_members<'a>(queue: &'a GraduationQueue, key: &str) -> Vec<&'a GraduationRun> {
    if let Some(holder) = holder_of_queue(queue, key) {
        return if holder.is_eligible() { vec![holder] } else { Vec::new() };
    }
    queue.runs.iter().filter(|run| run.queue_key() == key && run.is_eligible()).collect()
}

/// GRD-FR-NYSH: every run the scheduler may start now, oldest first in the
/// project's run order, taken across every queue.
///
/// A queue that a run holds offers that run alone, and only while it waits to be
/// dispatched again (GRD-FR-BNTC). A run that is not eligible is passed over,
/// and it blocks no run of another queue. A queue may list several runs: the
/// scheduler starts the first one it can and then passes over that queue, so
/// each queue still starts one run at a time.
pub fn dispatch_candidates(queue: &GraduationQueue) -> Vec<&GraduationRun> {
    let held: std::collections::BTreeSet<String> =
        queue.runs.iter().filter(|run| run.holds_queue()).map(|run| run.queue_key()).collect();
    queue
        .runs
        .iter()
        .filter(|run| run.is_eligible() && (run.holds_queue() || !held.contains(&run.queue_key())))
        .collect()
}

/// GRD-FR-KKKN: the runs that hold a project slot now, by id.
///
/// Read from the stored runs, so a run at rest holds its slot as a run at work
/// does, and a relaunch frees none (GRD-FR-BSWV).
pub fn slot_holders(queue: &GraduationQueue) -> std::collections::BTreeSet<String> {
    queue.runs.iter().filter(|run| run.holds_slot()).map(|run| run.id.clone()).collect()
}

/// GRD-FR-VLFO: one queue, in the project's run order.
pub fn queue_of<'a>(queue: &'a GraduationQueue, key: &str) -> Vec<&'a GraduationRun> {
    queue.runs.iter().filter(|run| run.queue_key() == key && run.state.waits_in_queue()).collect()
}

/// GRD-FR-RHNP: a run's index in its own queue, counted from the earliest
/// member as zero.
pub fn position_in_queue(queue: &GraduationQueue, run_id: &str) -> Option<usize> {
    let run = queue.runs.iter().find(|r| r.id == run_id)?;
    queue_of(queue, &run.queue_key()).iter().position(|r| r.id == run_id)
}

/// WKS-FR-YBST: how many non-terminal runs each stream holds.
///
/// Read from the project's run order index alone. Enumerating streams is a
/// listing operation, and opening one record per run to count them would make
/// the cost of the stream list grow with every run the project has ever made.
pub fn queued_counts_by_stream(
    fs: &fsa::FsAccess,
    base: &StoreBase,
    project_key: &str,
) -> std::collections::BTreeMap<String, u32> {
    let mut counts: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for entry in store::read_queue_index(fs, base, project_key).runs {
        // A direct run on an ordinary worktree names no stream and counts for
        // none; a direct run on a stream's working copy counts for that stream
        // (WKS-FR-YBST).
        if entry.state.is_terminal() || entry.stream_id.is_empty() {
            continue;
        }
        *counts.entry(entry.stream_id).or_insert(0) += 1;
    }
    counts
}

/// WKS-FR-KHJS: each stream's newest merge run that is neither discarded nor
/// archived, with its state.
///
/// Read from the run order index alone, like the depth of a queue
/// (WKS-FR-YBST): a stream listing opens no run record.
pub fn merge_runs_by_stream(
    fs: &fsa::FsAccess,
    base: &StoreBase,
    project_key: &str,
) -> std::collections::BTreeMap<String, (String, GraduationRunState)> {
    let mut found: std::collections::BTreeMap<String, (String, GraduationRunState)> =
        std::collections::BTreeMap::new();
    // The order runs earliest to latest, so the last entry of a stream is its
    // newest.
    for entry in store::read_queue_index(fs, base, project_key).runs {
        // GRD-FR-PQKY: a pull run carries a worktree, and is never a stream's
        // merge run.
        if !entry.merge
            || entry.archived
            || entry.stream_id.is_empty()
            || !entry.worktree_path.is_empty()
            || entry.state == GraduationRunState::Discarded
        {
            continue;
        }
        found.insert(entry.stream_id.clone(), (entry.run_id, entry.state));
    }
    found
}

/// The queues the project's runs belong to, in the order they first appear.
pub fn streams_with_runs(queue: &GraduationQueue) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for run in &queue.runs {
        let key = run.queue_key();
        if !seen.iter().any(|s| s == &key) {
            seen.push(key);
        }
    }
    seen
}

/// GRD-FR-OYPY: the dispatched direct run of the open project, if one stands.
///
/// Read from the run order index alone, so a switching route checks it without
/// opening a run record (WTC-FR-FBJQ). Returns the run's id.
pub fn dispatched_direct_run<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<String> {
    let key = project_key(app);
    if key.is_empty() {
        return None;
    }
    let fs = store::store_fs(app).ok()?;
    let base = store::store_base(app).ok()?;
    store::read_queue_index(&fs, &base, &key)
        .runs
        .into_iter()
        .find(|entry| entry.dispatched_direct && !entry.state.is_terminal())
        .map(|entry| entry.run_id)
}

/// `CEP-change-edit-proposals.md` CEP-FR-ESQR: the run of the stream that is
/// `working` or `reviewing`, if one stands. Read from the run order index
/// alone, so a decision checks it without opening a run record.
pub fn agent_work_run_on_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Option<String> {
    let key = project_key(app);
    if key.is_empty() || stream_id.is_empty() {
        return None;
    }
    let fs = store::store_fs(app).ok()?;
    let base = store::store_base(app).ok()?;
    agent_work_run_in(&store::read_queue_index(&fs, &base, &key), stream_id)
}

/// CEP-FR-ESQR: the run of `stream_id` in `index` that is `working` or
/// `reviewing`. A queued, resting, or terminal run, or a run of another
/// stream, holds no working copy write.
pub fn agent_work_run_in(index: &store::QueueIndex, stream_id: &str) -> Option<String> {
    index
        .runs
        .iter()
        .find(|entry| entry.stream_id == stream_id && entry.state.is_agent_work())
        .map(|entry| entry.run_id.clone())
}

/// `GTC-git.md` GTC-FR-TRWC: the live run that stops a pull of the worktree at
/// `worktree_path`, with whether it is a pull run.
///
/// A pull run that has not ended stops it whether or not it was dispatched,
/// and a direct run stops it only once dispatched. Read from the run order
/// index and from the direct claim held in memory, as WTC-FR-FBJQ reads it.
pub fn live_run_on_worktree<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    worktree_path: &str,
) -> Option<(String, bool)> {
    let key = project_key(app);
    if key.is_empty() {
        return None;
    }
    let fs = store::store_fs(app).ok()?;
    let base = store::store_base(app).ok()?;
    let index = store::read_queue_index(&fs, &base, &key);
    let found = index.runs.iter().find(|entry| {
        !entry.state.is_terminal()
            && entry.worktree_path == worktree_path
            && (entry.merge || entry.dispatched_direct)
    });
    if let Some(entry) = found {
        return Some((entry.run_id.clone(), entry.merge));
    }
    let claimed =
        app.try_project_store::<GraduationState>().and_then(|state| state.direct_claim())?;
    let run = runs::load_run(app, &claimed).ok()?;
    let on_this = run.direct_target.as_ref().is_some_and(|t| t.worktree_path == worktree_path);
    on_this.then(|| (run.id.clone(), run.is_merge()))
}

/// GRD-FR-DXWL: the draft's non-terminal run, if it has one.
pub(super) fn non_terminal_run_for_draft<'a>(
    queue: &'a GraduationQueue,
    draft_id: &str,
) -> Option<&'a GraduationRun> {
    queue.runs.iter().find(|r| r.input.draft_id == draft_id && !r.state.is_terminal())
}

/// The most recent run for a draft, terminal or not.
pub fn latest_run_for<'a>(queue: &'a GraduationQueue, draft_id: &str) -> Option<&'a GraduationRun> {
    queue.runs.iter().rev().find(|r| r.input.draft_id == draft_id)
}

/// DRS-FR-KQTW: whether the draft's `graduated` status stands.
///
/// It stands while any run of that draft has committed its work onto a stream
/// and is not `discarded`.
pub fn draft_graduation_stands(queue: &GraduationQueue, draft_id: &str) -> bool {
    queue.runs.iter().any(|run| {
        run.input.draft_id == draft_id
            && !run.commits.is_empty()
            && run.state != GraduationRunState::Discarded
    })
}

/// DRS-FR-18: one draft's row in the Drafts panel.
pub fn draft_graduation(queue: &GraduationQueue, draft_id: &str) -> Option<DraftGraduation> {
    let run = latest_run_for(queue, draft_id)?;
    Some(DraftGraduation {
        run_id: run.id.clone(),
        state: run.state,
        locked: run.locks_draft(),
        graduated: draft_graduation_stands(queue, draft_id),
        openspec_change: run.openspec.as_ref().map(|data| DraftOpenSpecChange {
            name: data.change.clone(),
            stream_id: run.stream_id.clone(),
        }),
    })
}

/// The active project's run order, or `None` where no project is open.
pub fn project_queue<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<GraduationQueue> {
    let key = project_key(app);
    if key.is_empty() {
        return None;
    }
    let fs = store::store_fs(app).ok()?;
    let base = store::store_base(app).ok()?;
    let mut queue = load_queue(&fs, &base, &key);
    // GRS-FR-ZTCF: every run this process writes is listed with its live log
    // indexes, so a stage is activatable from its first durable record.
    for run in &mut queue.runs {
        logs::overlay_live(app, run);
        super::live_turn::overlay(run);
    }
    Some(queue)
}

/// The open project's key, or an empty string where no project is open.
pub(super) fn project_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> String {
    app.open_project_state().map(|state| state.slot_key()).unwrap_or_default()
}

/// GHP-FR-SRDL: refuse a publication against a draft a **non-terminal** run
/// holds.
///
/// Weaker than [`require_unlocked_draft`] on purpose: a `graduated` draft is
/// publishable, because publication changes the draft's metadata and not its
/// prompt or its local graduation. What it refuses is a draft an agent is
/// working from right now.
pub fn require_no_running_graduation<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    draft_id: &str,
) -> Result<(), String> {
    let Some(queue) = project_queue(app) else {
        return Ok(());
    };
    if non_terminal_run_for_draft(&queue, draft_id).is_some() {
        return Err(ERR_DRAFT_LOCKED.to_string());
    }
    Ok(())
}

/// DRS-FR-19: refuse a draft-storage write against a draft a run holds.
pub fn require_unlocked_draft<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    draft_id: &str,
) -> Result<(), String> {
    let Some(queue) = project_queue(app) else {
        return Ok(());
    };
    if non_terminal_run_for_draft(&queue, draft_id).is_some()
        || draft_graduation_stands(&queue, draft_id)
    {
        return Err(ERR_DRAFT_LOCKED.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod agent_work_tests {
    use super::*;
    use crate::graduation::GraduationRunState as S;

    fn entry(run: &str, stream: &str, state: S) -> store::QueueIndexEntry {
        store::QueueIndexEntry {
            run_id: run.into(),
            stream_id: stream.into(),
            state,
            ..Default::default()
        }
    }

    // CEP-FR-ESQR: only a `working` or `reviewing` run of the stream makes it
    // busy.
    #[test]
    fn only_a_working_or_reviewing_run_of_the_stream_is_busy() {
        let mut index = store::QueueIndex::default();
        for (run, state) in [
            ("q", S::Queued),
            ("a", S::AwaitingAuthor),
            ("b", S::Blocked),
            ("i", S::Interrupted),
            ("c", S::Completed),
            ("f", S::Failed),
        ] {
            index.runs.push(entry(run, "s1", state));
        }
        index.runs.push(entry("other", "s2", S::Working));
        assert_eq!(agent_work_run_in(&index, "s1"), None);
        index.runs.push(entry("w", "s1", S::Working));
        assert_eq!(agent_work_run_in(&index, "s1").as_deref(), Some("w"));
        index.runs.retain(|e| e.run_id != "w");
        index.runs.push(entry("r", "s1", S::Reviewing));
        assert_eq!(agent_work_run_in(&index, "s1").as_deref(), Some("r"));
        assert_eq!(agent_work_run_in(&index, "s2").as_deref(), Some("other"));
    }
}

/// Whether any run of the open project is at work or holds a queue.
///
/// The migration to the `synthesis` branch asks it, because a branch rename must
/// not happen under a running agent.
pub fn any_run_active<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    project_queue(app)
        .is_some_and(|queue| queue.runs.iter().any(|run| run.state.is_agent_work() || run.state.holds_queue()))
}
