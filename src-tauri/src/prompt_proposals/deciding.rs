//! Deciding the hunks of a prompt change proposal
//! (`PCP-prompt-change-proposals.md` PCP-FR-ZQAH, PCP-FR-RJHN, PCP-FR-HLDQ,
//! PCP-FR-RSLV).

use super::*;

/// Which way a decision went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Decision {
    Accept,
    Decline,
}

/// What the author decided about one proposal: the proposal, the direction,
/// the one hunk it settles (`None` for a decline of every undecided hunk), the
/// feedback the author wrote, and who decided.
pub(super) struct DecisionRequest<'a> {
    pub(super) proposal_id: &'a str,
    pub(super) decision: Decision,
    pub(super) hunk: Option<&'a str>,
    pub(super) feedback: Option<&'a str>,
    pub(super) by: &'a Participant,
    /// EDN-FR-FWKY: where an accepted hunk is written. An accept needs one.
    pub(super) target: Option<&'a Target>,
}

/// One decision, whichever way it went (PCP-FR-ZQAH, PCP-FR-RJHN, PCP-FR-RSLV).
pub(super) fn decide<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    request: DecisionRequest<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let DecisionRequest { proposal_id, decision, hunk, feedback, by, target } = request;
    let held = read_proposal(store, proposal_id)?;
    // PCP-FR-14: checked before the artifact lock is taken, so a decision made
    // while an acceptance of this proposal is in flight is refused rather than
    // queued behind it.
    if is_accepting(proposal_id) {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    }
    // PCP-FR-18 / PCP-FR-14: held for the whole decision.
    let _guard = artifact_lock(&held.artifact_id);
    // PCP-FR-14: reconciled before the proposal is reported in any state.
    reconcile_locked(app, root, store, proposal_id)?;
    let mut record = read_proposal(store, proposal_id)?;

    // PCP-FR-18: a resolved proposal takes no further decision, of either kind.
    // Completing an owed comment is `complete_prompt_change_decision`'s.
    if record.state != PromptProposalState::Pending {
        return Err(ERR_ALREADY_DECIDED.to_string());
    }
    refuse_while_owed(store, proposal_id)?;
    // PCP-FR-ZQAH / PCP-FR-RJHN: a rejection settles an undecided hunk, and an
    // acceptance an undecided or a rejected one. An accepted hunk is final.
    if let Some(hunk_id) = hunk {
        check_open(&record, hunk_id, decision)?;
    }
    // PCP-FR-RSLV: only the decision that leaves no hunk undecided appends a
    // comment.
    let resolves = match hunk {
        None => true,
        Some(hunk_id) => {
            !record.ledger.iter().any(|row| row.id != hunk_id && row.state.is_undecided())
        }
    };

    // PCP-FR-12 / PCP-FR-19: an acceptance refuses a target that is gone or no
    // longer a prompt; a rejection clears such a proposal.
    if decision == Decision::Accept {
        // PCP-FR-19 / PCP-FR-BPII: a diagram hunk of an Architecture file is
        // accepted too. EDN-FR-BUCE: the start of a task has no file to check.
        if let Some(root) = target.and_then(Target::root) {
            require_proposable_artifact(root, &record.artifact_id, hunk_is_diagram(&record, hunk))?;
        }
    }

    let (thread_artifact, discussion) = locate_thread(root, store, &record.thread_id)?;
    // PCP-FR-16: the conditions that would make the append impossible are
    // checked **before anything is written**.
    if comments::thread_at(store, thread_ref(&thread_artifact, discussion), &record.thread_id)?
        .resolved
    {
        return Err(comments::ERR_DISCUSSION_RESOLVED.to_string());
    }

    if decision == Decision::Accept {
        let hunk_id = hunk.ok_or(ERR_HUNK_NOT_FOUND)?;
        return accept_at(
            app,
            root,
            store,
            &record,
            Acceptance {
                hunk_ids: &[hunk_id],
                stopped: None,
                thread_artifact: &thread_artifact,
                discussion,
                feedback,
                by,
                tells: true,
                target: target.ok_or(edit_destination::ERR_DESTINATION_REQUIRED)?,
            },
            tracker,
        );
    }

    // PCP-FR-RJHN: a rejection **writes nothing into the project** — no
    // artifact write, no journal begun. One naming a hunk rejects that hunk;
    // one naming none rejects every hunk still undecided.
    //
    // The record moves before the comment is appended, so a comment that will
    // not append leaves the decision made and the conversation one line short,
    // rather than a conversation saying the proposal was declined while the
    // record still reads pending.
    let dir = ensure_folder(store)?;
    let now = now_rfc3339();
    for row in record.ledger.iter_mut() {
        let settles = match hunk {
            Some(hunk_id) => row.id == hunk_id,
            None => row.state.is_undecided(),
        };
        if settles {
            row.state = HunkState::Rejected;
            row.decided_at = Some(now.clone());
        }
    }
    record.comment_owed = false;
    ledger::resettle(&mut record);
    store
        .write_toml_atomic(at(&dir, proposal_id, RECORD_EXT), &record)
        .map_err(|e| e.to_string())?;

    if !resolves {
        announce(app, store, &BUFFER, &record, PromptProposalChangeCause::Decided);
        return Ok(PromptDecisionOutcome {
            proposal: served(app, store, &record),
            resolved: false,
            comment_id: None,
            origin_kind: origin_kind_of(discussion),
            stopped: None,
        });
    }

    // Minted here so the caller can name it as the fresh turn's trigger
    // (PCR-FR-14) without re-folding the thread to find what was just appended.
    let comment_id = new_note_id();
    let appended = comments::add_comment_with_id(
        store,
        thread_ref(&thread_artifact, discussion),
        &record.thread_id,
        comment_id.clone(),
        decision_body(
            &record.path,
            &record.counts,
            record.candidate_edited,
            feedback,
            places_of(&record, root),
        ),
        by,
        &now_rfc3339(),
    );
    let comment_id = match appended {
        Ok(thread) => {
            crate::agent_conversations::retire_recoverable_for_human_comment(
                app,
                &record.thread_id,
            );
            comments::emit_discussion_changed(app, &thread);
            Some(comment_id)
        }
        Err(reason) => {
            log_refusal(app, "decline_comment", &reason);
            None
        }
    };

    announce(app, store, &BUFFER, &record, PromptProposalChangeCause::Decided);
    Ok(PromptDecisionOutcome {
        proposal: served(app, store, &record),
        resolved: true,
        comment_id,
        origin_kind: origin_kind_of(discussion),
        stopped: None,
    })
}

/// EDN-FR-TMEN, EDN-FR-BUCE: accept at the place of the acceptance: a file, or the
/// start of a task.
fn accept_at<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    record: &PromptChangeProposal,
    acceptance: Acceptance<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    if acceptance.target.root().is_some() {
        return accept_locked(app, root, store, record, acceptance, tracker);
    }
    // EDN-FR-TSRK: the start of the task gives it a branch, and then reads what waits.
    // So an accept that does not see the branch here is seen by the start.
    let waits = acceptance.target.landed.destination.clone();
    let now = edit_destination::settled(app, waits.clone());
    if now == waits {
        return waiting::accept_for_start(app, root, store, record, acceptance);
    }
    let target = edit_destination::target_of(app, root, &now)?;
    accept_locked(app, root, store, record, Acceptance { target: &target, ..acceptance }, tracker)
}

/// EDN-FR-KLLN: where the accepted hunks of a proposal are that are not in the active
/// worktree at `root`. Two accepts can have two places.
pub(super) fn places_of(record: &PromptChangeProposal, root: &fs::RootFs) -> Option<String> {
    let active = Target::active(root).landed.destination;
    let accepted = record.ledger.iter().filter(|row| row.state == HunkState::Accepted);
    let landed: Vec<&LandedAt> = accepted.filter_map(|row| row.landed_at.as_ref()).collect();
    let mut places: Vec<(&LandedAt, usize)> = Vec::new();
    for place in landed.iter().filter(|place| place.destination != active) {
        match places.iter_mut().find(|(held, _)| held.destination == place.destination) {
            Some((_, count)) => *count += 1,
            None => places.push((place, 1)),
        }
    }
    let said: Vec<String> = places
        .into_iter()
        .map(|(place, count)| place.sentence((count < landed.len()).then_some(count)))
        .collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// PCP-FR-14, PCP-FR-SEAY: a journal that a reconciliation left standing holds a
/// decision comment that could not be appended. No other operation replaces that
/// journal before the comment is appended. On a pending proposal it is the
/// comment of an undo.
pub(super) fn refuse_while_owed(store: &fs::RootFs, proposal_id: &str) -> Result<(), String> {
    if store.file_info(at(&proposals_dir(store)?, proposal_id, JOURNAL_EXT)).is_ok() {
        return Err(ERR_ACCEPTANCE_INCOMPLETE.to_string());
    }
    Ok(())
}

/// PCP-FR-ZQAH / PCP-FR-RJHN / PCP-FR-18: whether one hunk is open to a
/// decision. A rejection settles an undecided hunk, and an acceptance an
/// undecided or a rejected one. An accepted hunk is final.
fn check_open(
    record: &PromptChangeProposal,
    hunk_id: &str,
    decision: Decision,
) -> Result<(), String> {
    let row = record.ledger.iter().find(|row| row.id == hunk_id).ok_or(ERR_HUNK_NOT_FOUND)?;
    // PCP-FR-18: the agent took this hunk back, so it is not decided.
    if row.state == HunkState::Withdrawn {
        return Err(ERR_HUNK_WITHDRAWN.to_string());
    }
    let open = row.state.is_undecided()
        || (decision == Decision::Accept && row.state == HunkState::Rejected);
    if !open {
        return Err(ERR_HUNK_ALREADY_DECIDED.to_string());
    }
    Ok(())
}

/// What the author accepted as one batch (PCP-FR-ZIHB): the proposal, the
/// hunks in order, the feedback, and who decided.
pub(super) struct BatchRequest<'a> {
    pub(super) proposal_id: &'a str,
    pub(super) hunk_ids: &'a [String],
    pub(super) feedback: Option<&'a str>,
    pub(super) by: &'a Participant,
    /// PCP-FR-TFQW: whether the acceptance appends its decision comment.
    pub(super) tells: bool,
    /// EDN-FR-FWKY.
    pub(super) target: &'a Target,
}

/// PCP-FR-ZIHB / PCP-FR-XTSA: accept the named hunks, in order, as one
/// acceptance. The first hunk that is refused stops the batch; the hunks
/// before it are accepted in the one transaction.
pub(super) fn accept_batch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    request: BatchRequest<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let BatchRequest { proposal_id, hunk_ids, feedback, by, tells, target } = request;
    let held = read_proposal(store, proposal_id)?;
    // PCP-FR-14: as for one hunk, a batch is refused while an acceptance runs.
    if is_accepting(proposal_id) {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    }
    let _guard = artifact_lock(&held.artifact_id);
    reconcile_locked(app, root, store, proposal_id)?;
    let record = read_proposal(store, proposal_id)?;
    if record.state != PromptProposalState::Pending {
        return Err(ERR_ALREADY_DECIDED.to_string());
    }
    refuse_while_owed(store, proposal_id)?;
    // PCP-FR-XTSA: the hunks are checked in order. The first that is refused
    // ends the list, and a refusal of the first is the call's own error.
    let mut open: Vec<&str> = Vec::with_capacity(hunk_ids.len());
    let mut stopped = None;
    // PCP-FR-12 / PCP-FR-BPII: whether the file takes a text hunk and a diagram
    // hunk, read once for the batch.
    let suits = |diagram: bool| match target.root() {
        Some(root) => require_proposable_artifact(root, &record.artifact_id, diagram).map(|_| ()),
        None => Ok(()),
    };
    let (for_text, for_diagram) = (suits(false), suits(true));
    // A hunk named twice is accepted once, where it is first named.
    let mut named = std::collections::HashSet::new();
    for hunk_id in hunk_ids.iter().filter(|id| named.insert(id.as_str())) {
        // PCP-FR-12 / PCP-FR-BPII: each hunk must suit the file's type, as for
        // the acceptance of one hunk.
        let suited = check_open(&record, hunk_id, Decision::Accept).and_then(|()| {
            if hunk_is_diagram(&record, Some(hunk_id)) {
                for_diagram.clone()
            } else {
                for_text.clone()
            }
        });
        match suited {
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
    let (thread_artifact, discussion) = locate_thread(root, store, &record.thread_id)?;
    // PCP-FR-16: checked before anything is written.
    if comments::thread_at(store, thread_ref(&thread_artifact, discussion), &record.thread_id)?
        .resolved
    {
        return Err(comments::ERR_DISCUSSION_RESOLVED.to_string());
    }
    accept_at(
        app,
        root,
        store,
        &record,
        Acceptance {
            hunk_ids: &open,
            stopped,
            thread_artifact: &thread_artifact,
            discussion,
            feedback,
            by,
            tells,
            target,
        },
        tracker,
    )
}

/// PCP-FR-HLDQ: hold one hunk for discussion, or release it. It decides
/// nothing: a held hunk is undecided and still occupies the artifact's one
/// slot.
pub fn hold_hunk_impl(
    store: &fs::RootFs,
    proposal_id: &str,
    hunk_id: &str,
    discussing: bool,
) -> Result<PromptChangeProposal, String> {
    let held = read_proposal(store, proposal_id)?;
    let _guard = artifact_lock(&held.artifact_id);
    // Read again inside the lock, so a decision that landed meanwhile is not
    // overwritten by a copy read before it.
    let mut record = read_proposal(store, proposal_id)?;
    let row = record.ledger.iter_mut().find(|row| row.id == hunk_id).ok_or(ERR_HUNK_NOT_FOUND)?;
    // PCP-FR-18: a withdrawn hunk is not held.
    if row.state == HunkState::Withdrawn {
        return Err(ERR_HUNK_WITHDRAWN.to_string());
    }
    if !row.state.is_undecided() {
        return Err(ERR_HUNK_ALREADY_DECIDED.to_string());
    }
    row.state = if discussing { HunkState::Discussing } else { HunkState::Pending };
    row.decided_at = None;
    ledger::resettle(&mut record);
    let dir = ensure_folder(store)?;
    store
        .write_toml_atomic(at(&dir, proposal_id, RECORD_EXT), &record)
        .map_err(|e| e.to_string())?;
    Ok(record)
}

/// PCP-FR-BPII: whether the ledger row of `hunk` is a diagram hunk. No hunk,
/// or a hunk the ledger does not hold, is not one.
pub(super) fn hunk_is_diagram(record: &PromptChangeProposal, hunk: Option<&str>) -> bool {
    hunk.is_some_and(|id| record.ledger.iter().any(|row| row.id == id && row.diagram))
}
