//! Accepted hunks that wait for the start of a task (`EDN-edit-destination.md`
//! EDN-FR-BUCE to EDN-FR-VERN).
//!
//! The task has no branch yet, so an accept writes no file. The ledger row says for
//! which item the hunk waits. The start of the item writes the hunks to its new
//! branch. A hunk that cannot be written returns to `pending`, and the start goes
//! on.

use super::*;
use crate::project::OpenProject as _;

/// The item that an accepted hunk waits for.
fn waits_for(row: &HunkLedgerRow) -> Option<&str> {
    match row.landed_at.as_ref().map(|landed| &landed.destination) {
        Some(EditDestination::TaskStart { item_id }) if row.state == HunkState::Accepted => {
            Some(item_id)
        }
        _ => None,
    }
}

fn waits_for_one(row: &HunkLedgerRow, items: &[String]) -> bool {
    waits_for(row).is_some_and(|item| items.iter().any(|one| one == item))
}

/// Move the named rows to `pending`, at no place.
fn reopen_rows(record: &mut PromptChangeProposal, ids: &[String]) {
    for row in record.ledger.iter_mut().filter(|row| ids.contains(&row.id)) {
        row.state = HunkState::Pending;
        row.decided_at = None;
        row.landed_at = None;
    }
    ledger::resettle(record);
}

/// EDN-FR-GTGG: record the choice of the author.
pub(crate) fn set_destination<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    proposal_id: &str,
    destination: EditDestination,
) -> Result<PromptChangeProposal, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let held = read_proposal(store, proposal_id)?;
    let _guard = artifact_lock(&held.artifact_id);
    let mut record = read_proposal(store, proposal_id)?;
    record.destination = Some(destination);
    write_record(store, &record)?;
    announce(app, store, &BUFFER, &record, PromptProposalChangeCause::Held);
    Ok(record)
}

fn write_record(store: &fs::RootFs, record: &PromptChangeProposal) -> Result<(), String> {
    let dir = ensure_folder(store)?;
    store
        .write_toml_atomic(at(&dir, &record.id, RECORD_EXT), record)
        .map_err(|_| ERR_WRITE_FAILED.to_string())
}

/// Append a comment of the author about a decision that wrote no file. A comment
/// that does not append leaves the decision made, as a decline does.
fn tell<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    thread_id: &str,
    (thread_artifact, discussion): (&str, bool),
    by: &Participant,
    body: String,
) -> Option<String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let comment_id = new_note_id();
    let thread = thread_ref(thread_artifact, discussion);
    let at = now_rfc3339();
    match comments::add_comment_with_id(store, thread, thread_id, comment_id.clone(), body, by, &at)
    {
        Ok(thread) => {
            crate::agent_conversations::retire_recoverable_for_human_comment(app, thread_id);
            comments::emit_discussion_changed(app, &thread);
            Some(comment_id)
        }
        Err(reason) => {
            log_refusal(app, "decision_comment", &reason);
            None
        }
    }
}

/// EDN-FR-BUCE: accept the hunks for the start of a task. It writes no file.
pub(super) fn accept_for_start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    record: &PromptChangeProposal,
    acceptance: Acceptance<'_>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Acceptance { hunk_ids, stopped, thread_artifact, discussion, feedback, by, .. } =
        acceptance;
    let landed = &acceptance.target.landed;
    let Some(_slot) = try_acceptance_slot(&record.id) else {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    };
    let mut decided = record.clone();
    let now = now_rfc3339();
    for row in decided.ledger.iter_mut().filter(|row| hunk_ids.contains(&row.id.as_str())) {
        row.state = HunkState::Accepted;
        row.decided_at = Some(now.clone());
        row.landed_at = Some(landed.clone());
    }
    ledger::resettle(&mut decided);
    // The undo is kept first: a record with no undo costs the author the undo.
    keep_waiting(store, &ensure_folder(store)?, &record.id, hunk_ids, landed)?;
    write_record(store, &decided)?;
    let resolved = decided.state != PromptProposalState::Pending;
    let comment_id = (resolved && acceptance.tells)
        .then(|| {
            let edited = decided.candidate_edited;
            let place = places_of(&decided, root);
            let body = decision_body(&record.path, &decided.counts, edited, feedback, place);
            tell(app, store, &record.thread_id, (thread_artifact, discussion), by, body)
        })
        .flatten();
    announce(app, store, &BUFFER, &decided, PromptProposalChangeCause::Decided);
    Ok(PromptDecisionOutcome {
        proposal: served(app, store, &decided),
        resolved,
        comment_id,
        origin_kind: origin_kind_of(discussion),
        stopped,
    })
}

/// EDN-FR-TSRK: the start of a task gives it a branch, and then reads what waits. A
/// start that did both before the accept was written did not see it, so the accept
/// looks one more time. The caller holds the lock of the artifact.
pub(super) fn follow_start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    done: PromptDecisionOutcome,
    waits: &EditDestination,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let now = edit_destination::settled(app, waits.clone());
    let EditDestination::TaskStart { item_id } = waits else { return Ok(done) };
    if now == *waits {
        return Ok(done);
    }
    let id = done.proposal.id.clone();
    let target = edit_destination::target_of(app, root, &now).ok();
    write_one(app, root, store, &id, std::slice::from_ref(item_id), target.as_ref(), tracker)?;
    let record = read_proposal(store, &id)?;
    let resolved = record.state != PromptProposalState::Pending;
    Ok(PromptDecisionOutcome { proposal: served(app, store, &record), resolved, ..done })
}

/// EDN-FR-VERN: take an accept back whose hunks wait. It writes no file.
pub(super) fn reopen<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    record: &PromptChangeProposal,
    ids: &[String],
    thread: (&str, bool),
    by: &Participant,
    body: Option<String>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let mut opened = record.clone();
    reopen_rows(&mut opened, ids);
    write_record(store, &opened)?;
    let _ = store.delete_under(&ensure_folder(store)?, format!("{}.{UNDO_EXT}", record.id), false);
    let comment_id = body.and_then(|body| tell(app, store, &record.thread_id, thread, by, body));
    announce(app, store, &BUFFER, &opened, PromptProposalChangeCause::Decided);
    Ok(PromptDecisionOutcome {
        proposal: served(app, store, &opened),
        resolved: opened.state != PromptProposalState::Pending,
        comment_id,
        origin_kind: origin_kind_of(thread.1),
        stopped: None,
    })
}

/// EDN-FR-DLXK: the hunks of `record` that wait for an item that cannot start any
/// more return to `pending`.
pub(super) fn reopen_orphans<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    record: &PromptChangeProposal,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let gone = |row: &&HunkLedgerRow| {
        waits_for(row).is_some_and(|item| edit_destination::is_item_open(app, item) == Some(false))
    };
    if !record.ledger.iter().any(|row| gone(&row)) {
        return;
    }
    let _guard = artifact_lock(&record.artifact_id);
    let Ok(mut now) = read_proposal(store, &record.id) else { return };
    let ids: Vec<String> = now.ledger.iter().filter(gone).map(|row| row.id.clone()).collect();
    reopen_rows(&mut now, &ids);
    if write_record(store, &now).is_ok() {
        log_recovery(app, "reopened", &now, "the task does not start any more");
        announce(app, store, &BUFFER, &now, PromptProposalChangeCause::Reconciled);
    }
}

/// EDN-FR-DLXK: [`reopen_orphans`] for each proposal of the project.
pub(crate) fn reopen_all_orphans<R: tauri::Runtime>(app: &tauri::AppHandle<R>)
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Some(project) = app.open_project_state() else { return };
    let Ok(store) = project.require_store() else { return };
    read_all(&store).iter().for_each(|record| reopen_orphans(app, &store, record));
}

/// EDN-FR-XHOI: write each hunk that waits for the start of the task `task_id`, which
/// starts at `destination` with a run of its own.
pub(crate) fn write_edits_of_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    task_id: &str,
    destination: &EditDestination,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Some(project) = app.open_project_state() else { return };
    let Ok(store) = project.require_store() else { return };
    // The plan is read only where an edit waits.
    if read_all(&store).iter().any(|record| record.ledger.iter().any(|r| waits_for(r).is_some())) {
        write_waiting(app, &edit_destination::names_of_task(app, task_id), destination);
    }
}

/// EDN-FR-XHOI, EDN-FR-VITX: write each hunk that waits for `item_id` to the branch
/// that the item just got. Nothing of it stops the start.
pub(crate) fn write_waiting_edits<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    item_id: &str,
    stream_id: &str,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let destination = EditDestination::Stream { stream_id: stream_id.to_string() };
    write_waiting(app, &[item_id.to_string()], &destination);
}

fn write_waiting<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    items: &[String],
    destination: &EditDestination,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    use crate::project_scope::ProjectStores as _;
    let Some(project) = app.open_project_state() else { return };
    let (Ok(root), Ok(store)) = (project.require_root(), project.require_store()) else { return };
    let waiting: Vec<PromptChangeProposal> = read_all(&store)
        .into_iter()
        .filter(|record| record.ledger.iter().any(|row| waits_for_one(row, items)))
        // `read_all` gives the newest first, and the oldest accept is written first.
        .rev()
        .collect();
    if waiting.is_empty() {
        return;
    }
    let Some(tracker) = app.try_project_store::<ContentTracker>() else {
        return log_refusal(app, "write_waiting_edits", ERR_NO_PROJECT_OPEN);
    };
    // EDN-FR-VITX: a branch with no folder takes no edit, so each one is open again.
    let target = edit_destination::target_of(app, &root, destination)
        .inspect_err(|code| log_refusal(app, "write_waiting_edits", code))
        .ok();
    for record in waiting {
        let _guard = artifact_lock(&record.artifact_id);
        let target = target.as_ref();
        if let Err(reason) = write_one(app, &root, &store, &record.id, items, target, &tracker) {
            log_refusal(app, "write_waiting_edits", &reason);
        }
        if *destination == EditDestination::Active {
            commit_here(app, &root, &record.artifact_id);
        }
    }
}

/// EDN-FR-XHOI: a run that works in the active worktree starts from a clean one, so
/// the text goes into a commit of its own.
fn commit_here<R: tauri::Runtime>(app: &tauri::AppHandle<R>, root: &fs::RootFs, id: &str)
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let message = format!("Edit {id}");
    match crate::git::commit_exact_paths(root, &message, &[id.to_string()]) {
        Err(reason) if reason != crate::git::ERR_NOTHING_TO_COMMIT => {
            log_refusal(app, "commit_waiting_edits", reason.lines().next().unwrap_or(""));
        }
        _ => {}
    }
}

/// The hunks of one proposal. The caller holds the lock of the artifact.
pub(super) fn write_one<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    items: &[String],
    target: Option<&Target>,
    tracker: &ContentTracker,
) -> Result<(), String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let record = read_proposal(store, proposal_id)?;
    let mut rows: Vec<&HunkLedgerRow> =
        record.ledger.iter().filter(|row| waits_for_one(row, items)).collect();
    // EDN-FR-XHOI: the order of the accepts. The sort is stable, so the hunks of one
    // accept keep the order of the text.
    rows.sort_by(|a, b| a.decided_at.cmp(&b.decided_at));
    let all: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    let mut left = all.clone();
    let mut lost = Vec::new();
    let (thread_artifact, discussion) =
        locate_thread(root, store, &record.thread_id).unwrap_or((String::new(), true));
    let by = Participant::synthesis();
    while let Some(target) = target.filter(|_| !left.is_empty()) {
        // The acceptance takes open hunks. The rows on the disk wait until it writes
        // them, so an application that stops here writes them at the next start.
        let mut open = read_proposal(store, proposal_id)?;
        let waits =
            |id: &String| open.ledger.iter().any(|row| row.id == *id && waits_for_one(row, items));
        let waiting: Vec<String> = all.iter().filter(|id| waits(id)).cloned().collect();
        reopen_rows(&mut open, &waiting);
        let hunk_ids: Vec<&str> = left.iter().map(String::as_str).collect();
        let acceptance = Acceptance {
            hunk_ids: &hunk_ids,
            stopped: None,
            thread_artifact: &thread_artifact,
            discussion,
            feedback: None,
            by: &by,
            // The comment of the author's decision stands already.
            tells: false,
            target,
        };
        let stopped = match accept_locked(app, root, store, &open, acceptance, tracker) {
            Ok(done) => match done.stopped {
                None => {
                    left.clear();
                    break;
                }
                Some(stop) => left.iter().position(|id| *id == stop.hunk_id),
            },
            // The first hunk is the one that was refused.
            Err(_) => Some(0),
        };
        let Some(stopped) = stopped else { break };
        lost.push(left[stopped].clone());
        left.drain(..=stopped);
    }
    lost.append(&mut left);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "waiting edits written at the start of a task",
        log_fields! {
            "proposalId" => proposal_id,
            "itemId" => items.first().map_or("", String::as_str),
            "asked" => all.len(),
            "returned" => lost.len(),
        },
    );
    if !lost.is_empty() {
        let mut opened = read_proposal(store, proposal_id)?;
        reopen_rows(&mut opened, &lost);
        write_record(store, &opened)?;
        announce(app, store, &BUFFER, &opened, PromptProposalChangeCause::Reconciled);
    }
    Ok(())
}
