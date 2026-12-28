//! Accepting the hunks of a task change proposal as one batch
//! (`DCP-task-change-proposals.md` DCP-FR-DRYI).
//!
//! One acceptance of many hunks: the hunks are applied in order to one running
//! text, and the result goes through the one transaction of
//! `DHS-task-history.md` (DHS-FR-15). So the task gets one prompt write, one
//! History version, one event, and at most one decision comment, however many
//! hunks the batch holds.

use super::*;
use crate::prompt_proposals::BatchStop;

/// DCP-FR-11 / DCP-FR-17 / DCP-FR-MKIM: whether one hunk is open to an
/// acceptance. An undecided or a rejected hunk is; an accepted or a withdrawn
/// one is not.
fn check_acceptable(record: &TaskChangeProposal, hunk_id: &str) -> Result<(), String> {
    let row = record.ledger.iter().find(|row| row.id == hunk_id).ok_or(ERR_HUNK_NOT_FOUND)?;
    if row.state == hunks::HunkState::Withdrawn {
        return Err(ERR_HUNK_WITHDRAWN.to_string());
    }
    if !(row.state.is_undecided() || row.state == hunks::HunkState::Rejected) {
        return Err(ERR_HUNK_ALREADY_DECIDED.to_string());
    }
    Ok(())
}

/// DCP-FR-DRYI / PCP-FR-XTSA: accept the named hunks, in order, as one
/// acceptance. The first hunk that is refused stops the batch. The hunks
/// before it are accepted in the one transaction; it and the hunks after it
/// keep their state. A refusal of the first hunk is the call's own error, and
/// nothing is written.
pub(crate) fn accept_hunks_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    hunk_ids: &[String],
    feedback: Option<&str>,
    by: &Participant,
) -> Result<DecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let (task_id, _) = find_proposal(root, proposal_id).ok_or(ERR_PROPOSAL_NOT_FOUND)?;
    // DRS-FR-QPSC / DRS-FR-19: as for one hunk, before the lock.
    tasks::require_not_github_shadow(root, &task_id)?;
    crate::graduation::require_unlocked_task(app, &task_id)?;
    let _guard = task_lock(&task_id);
    // DCP-FR-28: reconciled first, and the record read again after it.
    crate::task_history::reconcile_locked(app, root, store, &task_id)?;
    let (_, mut record) = find_proposal(root, proposal_id).ok_or(ERR_PROPOSAL_NOT_FOUND)?;
    let (file_rel, origin_kind) = locate_thread(store, &task_id, &record.thread_id)?;
    if record.state != ProposalState::Pending {
        return Err(ERR_ALREADY_DECIDED.to_string());
    }
    let dir = tasks::task_proposals_dir(root, &task_id)?;
    backfill_legacy_ledger(root, &dir, &mut record, &prompt_of(root, &task_id));

    // PCP-FR-XTSA: the hunks are checked in order, and the first refused one
    // ends the list.
    let mut open: Vec<&str> = Vec::with_capacity(hunk_ids.len());
    let mut stopped = None;
    // A hunk named twice is accepted once, where it is first named.
    let mut named = std::collections::HashSet::new();
    for hunk_id in hunk_ids.iter().filter(|id| named.insert(id.as_str())) {
        match check_acceptable(&record, hunk_id) {
            Ok(()) => open.push(hunk_id.as_str()),
            Err(error) if open.is_empty() => return Err(error),
            Err(error) => {
                stopped = Some(BatchStop { hunk_id: hunk_id.clone(), error });
                break;
            }
        }
    }
    if open.is_empty() {
        return Err(ERR_HUNK_NOT_FOUND.to_string());
    }

    // DCP-FR-18: the prompt the proposal names must still be the task's.
    let prompt = tasks::require_prompt(root, &task_id)?;
    if record.path != prompt {
        return Err(ERR_PATH_MISSING.to_string());
    }
    let prompt_body = tasks::load_task_file_impl(root, &task_id, &prompt)
        .map(|contents| contents.body)
        .unwrap_or_default();
    // DCP-FR-15: checked before anything is written.
    if comments::thread_at(store, thread_ref(&task_id, file_rel.as_ref()), &record.thread_id)?
        .resolved
    {
        return Err(comments::ERR_DISCUSSION_RESOLVED.to_string());
    }

    // DCP-FR-DRYI: each hunk resolves against the text the hunks before it
    // produced. A hunk that does not resolve stops the batch there.
    let (doc, _legacy) = read_hunk_document(root, &dir, proposal_id, &prompt_body)?;
    let mut running = prompt_body;
    let mut accepted: Vec<String> = Vec::with_capacity(open.len());
    for hunk_id in open {
        let applied = doc.find(hunk_id).ok_or(ERR_HUNK_NOT_FOUND).and_then(|one| {
            let before = anchors::normalise_newlines(one.before_text());
            let at = anchors::resolve(
                &anchors::normalise_newlines(&running),
                one.kind,
                &before,
                &one.anchor,
            );
            hunks::apply_hunk(&running, one, at).ok_or(ERR_ANCHOR_LOST)
        });
        match applied {
            Ok(next) => {
                running = next;
                accepted.push(hunk_id.to_string());
            }
            Err(error) if accepted.is_empty() => return Err(error.to_string()),
            Err(error) => {
                stopped =
                    Some(BatchStop { hunk_id: hunk_id.to_string(), error: error.to_string() });
                break;
            }
        }
    }

    // DCP-FR-15: the batch resolves the proposal when no hunk it does not
    // accept is still undecided.
    let resolves =
        !record.ledger.iter().any(|row| !accepted.contains(&row.id) && row.state.is_undecided());
    let counts = hunks::HunkCounts::of(record.ledger.iter().map(|row| {
        if accepted.contains(&row.id) {
            hunks::HunkState::Accepted
        } else {
            row.state
        }
    }));
    let mut ids = accepted.into_iter();
    let first = ids.next();
    let outcome = crate::task_history::apply_acceptance_locked(
        app,
        root,
        store,
        crate::task_history::Acceptance {
            proposal: &record,
            hunk_id: first,
            more_hunk_ids: ids.collect(),
            resolves,
            candidate: &running,
            comment_body: decision_body(
                Decision::Accept,
                &record.path,
                record.candidate_edited,
                &counts,
                feedback,
            ),
            comment_by: by,
        },
    )?;
    // DCP-FR-16: one event for the whole batch, after the transaction commits.
    announce(app, &BUFFER, &outcome.proposal, ProposalChangeCause::Decided);
    Ok(DecisionOutcome {
        proposal: outcome.proposal,
        comment_id: outcome.comment_id,
        origin_kind,
        stopped,
    })
}
