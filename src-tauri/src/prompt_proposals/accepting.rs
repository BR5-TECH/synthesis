//! Accepting one hunk of a prompt change proposal, as one transaction with one
//! commit point (`PCP-prompt-change-proposals.md` PCP-FR-14, PCP-FR-ZQAH).

use super::*;
use crate::text_hunks::hunks as text;

/// PCP-FR-RSLV: the decision comment's body — a sentence on where the proposal
/// ended, the tally of its hunks by final state, whether the author rewrote
/// any hunk, then the author's feedback where they wrote any.
///
/// Prose rather than a marker, because a reader scrolling the thread months
/// later reads the offer and the answer in sequence.
pub(super) fn decision_body(
    path: &str,
    counts: &HunkCounts,
    edited: bool,
    feedback: Option<&str>,
    // EDN-FR-KLLN: where the accepted hunks are, where the agent does not read it.
    place: Option<String>,
) -> String {
    let sentence = match (derive_state(counts), edited) {
        (PromptProposalState::Accepted, false) => {
            format!("Accepted the proposed change to `{path}`.")
        }
        (PromptProposalState::Accepted, true) => {
            format!("Accepted an edited version of the proposed change to `{path}`.")
        }
        (_, false) => format!("Declined the proposed change to `{path}`."),
        (_, true) => format!("Declined the proposed change to `{path}`, having edited it first."),
    };
    let sentence =
        format!("{sentence} {} accepted, {} rejected.", counts.accepted, counts.rejected);
    let sentence = match place {
        Some(place) => format!("{sentence} {place}"),
        None => sentence,
    };
    match feedback.map(str::trim).filter(|f| !f.is_empty()) {
        Some(feedback) => format!("{sentence}\n\n{feedback}"),
        None => sentence,
    }
}

/// The hunks an acceptance settles, the thread that receives the decision
/// comment, and the author's own part of the decision (PCP-FR-ZQAH,
/// PCP-FR-ZIHB, PCP-FR-RSLV).
pub(super) struct Acceptance<'a> {
    /// The hunks to accept, in order. One for a single acceptance; never
    /// empty.
    pub(super) hunk_ids: &'a [&'a str],
    /// PCP-FR-XTSA: why the caller already stopped the batch before these
    /// hunks, if it did.
    pub(super) stopped: Option<BatchStop>,
    pub(super) thread_artifact: &'a str,
    pub(super) discussion: bool,
    pub(super) feedback: Option<&'a str>,
    pub(super) by: &'a Participant,
    /// PCP-FR-RSLV, PCP-FR-TFQW: whether the decision comment is appended.
    pub(super) tells: bool,
    /// EDN-FR-TMEN: where the hunks are written.
    pub(super) target: &'a Target,
}

/// PCP-FR-ZQAH / PCP-FR-ZIHB / PCP-FR-14: accept one or more hunks of a
/// pending proposal, as one transaction with one commit point.
///
/// Each hunk is resolved against the file **as it stands on disk now**, with
/// the hunks before it already spliced in. No baseline checksum is compared.
/// A legacy proposal's one hunk is accepted as a whole-file replacement
/// (PCP-FR-LGXQ).
///
/// PCP-FR-XTSA: a hunk that does not resolve stops the batch there. The hunks
/// before it are accepted, and it and the hunks after it are left as they are.
/// When the first hunk does not resolve, nothing is written and its typed error
/// is returned.
pub(super) fn accept_locked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    // The active worktree, which the agent of the discussion reads.
    active: &fs::RootFs,
    store: &fs::RootFs,
    record: &PromptChangeProposal,
    acceptance: Acceptance<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Acceptance {
        hunk_ids,
        mut stopped,
        thread_artifact,
        discussion,
        feedback,
        by,
        tells,
        target,
    } = acceptance;
    let first_id = *hunk_ids.first().ok_or(ERR_HUNK_NOT_FOUND)?;
    // PCP-FR-14: one acceptance of a proposal at a time.
    let Some(_slot) = try_acceptance_slot(&record.id) else {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    };

    // EDN-FR-BUCE: the start of a task has no file yet.
    let Some(root) = target.root() else {
        return Err(edit_destination::ERR_DESTINATION_REQUIRED.to_string());
    };
    let dir = ensure_folder(store)?;
    let any_diagram = hunk_ids.iter().any(|id| hunk_is_diagram(record, Some(id)));
    let artifact_path = require_proposable_artifact(root, &record.artifact_id, any_diagram)?;
    let current = root.read_text(&artifact_path).map_err(|_| ERR_ARTIFACT_NOT_FOUND.to_string())?;
    let (doc, legacy) = read_hunk_document(store, &dir, &record.id, &current)?;
    let mut accepted_ids: Vec<&str> = Vec::with_capacity(hunk_ids.len());
    let candidate = if legacy {
        // PCP-FR-LGXQ: the whole text would remove what only that branch has.
        let here = || active.read_text(active.path().join(&record.artifact_id)).ok();
        if !target.is_active && here().as_deref() != Some(current.as_str()) {
            return Err(ERR_ANCHOR_LOST.to_string());
        }
        // PCP-FR-LGXQ: the whole candidate, verbatim, as it always meant. A
        // legacy proposal holds one hunk.
        accepted_ids.push(first_id);
        store
            .read_text(at(&dir, &record.id, CONTENT_EXT))
            .map_err(|_| ERR_PROPOSAL_NOT_FOUND.to_string())?
    } else {
        let mut running = current.clone();
        for &hunk_id in hunk_ids {
            let applied = doc.find(hunk_id).ok_or(ERR_HUNK_NOT_FOUND).and_then(|hunk| {
                let before = anchors::normalise_newlines(hunk.before_text());
                let placed = anchors::resolve(
                    &anchors::normalise_newlines(&running),
                    hunk.kind,
                    &before,
                    &hunk.anchor,
                );
                // PCP-FR-ZQAH: re-resolved here against disk, with the hunks
                // before it applied, rather than trusting what the surface last
                // showed. A lost hunk is refused.
                text::apply_hunk(&running, hunk, placed).ok_or(ERR_ANCHOR_LOST)
            });
            match applied {
                Ok(next) => {
                    running = next;
                    accepted_ids.push(hunk_id);
                }
                // PCP-FR-XTSA: the first hunk refused writes nothing.
                Err(error) if accepted_ids.is_empty() => return Err(error.to_string()),
                Err(error) => {
                    stopped =
                        Some(BatchStop { hunk_id: hunk_id.to_string(), error: error.to_string() });
                    break;
                }
            }
        }
        running
    };

    // PCP-FR-RSLV: this acceptance resolves the proposal when no hunk that it
    // does not accept is still undecided. The act of PCP-FR-TFQW owes no comment.
    let resolves = tells
        && !record
            .ledger
            .iter()
            .any(|row| !accepted_ids.contains(&row.id.as_str()) && row.state.is_undecided());
    let prior_rows = accepted_ids
        .iter()
        .map(|id| record.ledger.iter().find(|row| row.id == *id).ok_or(ERR_HUNK_NOT_FOUND))
        .collect::<Result<Vec<_>, _>>()?;
    let prior_row = prior_rows[0];
    let mut decided = record.clone();
    let now = now_rfc3339();
    for row in decided.ledger.iter_mut() {
        if accepted_ids.contains(&row.id.as_str()) {
            row.state = HunkState::Accepted;
            row.decided_at = Some(now.clone());
            row.landed_at = Some(target.landed.clone());
        }
    }
    ledger::resettle(&mut decided);
    decided.comment_owed = resolves;

    // PCP-FR-14: the comment's identity and its `event_id` are minted in
    // advance, so a re-append after a crash contributes nothing a second time
    // (CMS-FR-06). An acceptance that does not resolve the proposal owes no
    // comment (PCP-FR-RSLV), so its journal carries no body.
    let journal = Journal {
        operation_id: new_note_id(),
        proposal_id: record.id.clone(),
        artifact_id: record.artifact_id.clone(),
        path: record.path.clone(),
        prior_sha256: String::new(),
        candidate_sha256: fs::sha256_bytes(normalise_for_write(root, &candidate).as_bytes()),
        comment_id: new_note_id(),
        event_id: new_note_id(),
        thread_id: record.thread_id.clone(),
        comment_body: if resolves {
            let edited = decided.candidate_edited;
            let places = places_of(&decided, active);
            decision_body(&record.path, &decided.counts, edited, feedback, places)
        } else {
            String::new()
        },
        created_at: now_rfc3339(),
        hunk_id: Some(first_id.to_string()),
        prior_state: prior_row.state,
        prior_decided_at: prior_row.decided_at.clone(),
        resolves,
        comment_by: by.clone(),
        more: prior_rows[1..]
            .iter()
            .map(|row| JournalHunk {
                id: row.id.clone(),
                prior_state: row.state,
                prior_decided_at: row.decided_at.clone(),
            })
            .collect(),
        undo: false,
        prior_resolved_at: None,
        landed_at: Some(target.landed.clone()),
    };
    let transaction = Transaction {
        dir: &dir,
        target,
        artifact_path: &artifact_path,
        record,
        decided: &decided,
        candidate: &candidate,
        journal,
        thread_artifact,
        discussion,
        stopped,
    };
    commit(app, store, transaction, tracker)
}

/// PCP-FR-14: one prepared write of the artifact, with the record as it stands
/// and as the write leaves it. An acceptance and the undo of one share it
/// (PCP-FR-SEAY).
pub(super) struct Transaction<'a> {
    pub(super) dir: &'a Path,
    /// EDN-FR-TMEN: the place of the file. It has a root.
    pub(super) target: &'a Target,
    pub(super) artifact_path: &'a Path,
    pub(super) record: &'a PromptChangeProposal,
    pub(super) decided: &'a PromptChangeProposal,
    /// The whole new text of the artifact.
    pub(super) candidate: &'a str,
    /// Its `prior_sha256` is set here, from the bytes that `.prior` holds.
    pub(super) journal: Journal,
    pub(super) thread_artifact: &'a str,
    pub(super) discussion: bool,
    pub(super) stopped: Option<BatchStop>,
}

/// PCP-FR-14: run one transaction to its end. The caller holds the lock of the
/// artifact and the acceptance slot of the proposal.
pub(super) fn commit<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    transaction: Transaction<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Transaction {
        dir,
        target,
        artifact_path,
        record,
        decided,
        candidate,
        journal,
        thread_artifact,
        discussion,
        stopped,
    } = transaction;
    let root = target.root().ok_or(edit_destination::ERR_DESTINATION_REQUIRED)?;
    // Everything from here to the commit point either lands or is undone whole,
    // and the artifact is never written by any of it.
    let prepared = || -> Result<Journal, String> {
        // PCP-FR-14: the artifact's whole current bytes, byte-for-byte and
        // unnormalised, written and then read back and checksummed.
        let prior = root.read_bytes(artifact_path).map_err(|e| e.to_string())?;
        store
            .write_bytes_atomic(at(dir, &record.id, PRIOR_EXT), &prior)
            .map_err(|e| e.to_string())?;
        let prior_sha256 =
            store.sha256_file(at(dir, &record.id, PRIOR_EXT)).map_err(|e| e.to_string())?;
        let journal = Journal { prior_sha256, ..journal.clone() };
        store
            .write_toml_atomic(at(dir, &record.id, JOURNAL_EXT), &journal)
            .map_err(|e| e.to_string())?;
        // The record moves before the artifact does, so a journal beside a
        // record reading the hunk `accepted` and an artifact still holding its
        // own bytes is exactly the "did not commit" reading of PCP-FR-14.
        store
            .write_toml_atomic(at(dir, &record.id, RECORD_EXT), decided)
            .map_err(|e| e.to_string())?;
        Ok(journal)
    };

    let journal = match prepared() {
        Ok(journal) => journal,
        Err(reason) => {
            // PCP-FR-14: the artifact was never written, so only this module's
            // own record is put back.
            let _ = roll_back(store, dir, &journal);
            log_recovery(app, "rollback", record, &reason);
            return Err(ERR_WRITE_FAILED.to_string());
        }
    };

    // ---- THE COMMIT POINT: the artifact write, atomic and last ---------------
    // PCP-FR-12 / PCP-FR-ZQAH: through `crate::artifacts`' own write path, which
    // stays the only write path for an artifact's file.
    let written = if target.is_active {
        crate::artifacts::save_validated_artifact(root, &record.artifact_id, candidate, tracker)
    } else {
        // The tracker knows the files of the active worktree alone.
        crate::artifacts::save_validated_untracked(root, &record.artifact_id, candidate)
    };
    if let Err(reason) = written {
        let _ = roll_back(store, dir, &journal);
        log_recovery(app, "rollback", record, &reason);
        return Err(ERR_WRITE_FAILED.to_string());
    }
    // PCP-FR-IYQE, PCP-FR-DVWF: what an undo needs, from the acceptance that
    // just landed; or nothing, where this was the undo.
    settle_undo(app, store, dir, &journal);
    // EDN-FR-ZWZC, EDN-FR-JNTL.
    edit_destination::after_write(app, target, &record.artifact_id, journal.undo);

    // Past the commit point a read that fails must not answer as a refusal:
    // the record written a moment ago is what the acceptance settled.
    let accepted = read_proposal(store, &record.id).unwrap_or_else(|_| decided.clone());
    let resolved = accepted.state != PromptProposalState::Pending;
    // PCP-FR-17: emitted **after** the commit point and never before.
    announce(app, store, &BUFFER, &accepted, PromptProposalChangeCause::Decided);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "prompt change acceptance committed",
        log_fields! {
            "artifactId" => &record.artifact_id,
            "proposalId" => &record.id,
            "hunkId" => journal.hunk(),
            "hunks" => journal.hunks().len(),
            "stopped" => stopped.as_ref().map(|s| s.error.as_str()).unwrap_or(""),
            "path" => &record.path,
            "operationId" => &journal.operation_id,
            "resolves" => resolved,
            "undo" => journal.undo,
            "destination" => target.landed.destination.kind(),
        },
    );

    // PCP-FR-RSLV: an acceptance that leaves a hunk undecided appends nothing.
    if !journal.resolves {
        finish(store, dir, &record.id);
        return Ok(PromptDecisionOutcome {
            proposal: served(app, store, &accepted),
            resolved,
            comment_id: None,
            origin_kind: origin_kind_of(discussion),
            stopped,
        });
    }

    // PCP-FR-14 / PCP-FR-16: the append is the tail of a successful acceptance.
    match append_decision(app, store, &journal, thread_artifact, discussion) {
        Ok(()) => {
            // PCP-FR-14 / PCP-FR-17: the event goes again with the settled
            // record. A listener that only reads events (a decision by tool,
            // PCR-FR-PFOW) then sees no owed comment that stays.
            let settled = match clear_owed(store, dir, &record.id) {
                Ok(cleared) => {
                    announce(app, store, &BUFFER, &cleared, PromptProposalChangeCause::Decided);
                    cleared
                }
                Err(reason) => {
                    // The comment landed, but the flag stays on disk. The next
                    // reconciliation clears it (PCP-FR-14).
                    logging::log_warn(
                        app,
                        &BUFFER,
                        &[Domain::Backend],
                        "prompt change owed flag not cleared",
                        log_fields! {
                            "artifactId" => &record.artifact_id,
                            "proposalId" => &record.id,
                            "reason" => &reason,
                        },
                    );
                    accepted
                }
            };
            finish(store, dir, &record.id);
            Ok(PromptDecisionOutcome {
                proposal: served(app, store, &settled),
                resolved,
                comment_id: Some(journal.comment_id),
                origin_kind: origin_kind_of(discussion),
                stopped,
            })
        }
        Err(reason) => {
            // PCP-FR-14: the acceptance landed and the comment is owed. The
            // journal and `.prior` stay on disk.
            log_recovery(app, "comment_owed", record, &reason);
            Err(ERR_ACCEPTANCE_INCOMPLETE.to_string())
        }
    }
}

/// PCP-FR-14 / PCP-FR-ZQAH: undo a transaction that never reached its commit
/// point.
///
/// It puts each hunk the journal names back to its prior row and leaves every
/// other hunk exactly as it stands — a whole-proposal rollback here would
/// destroy decisions that already committed. The rollback is read back and
/// verified before the journal and `.prior` are removed.
pub(super) fn roll_back(store: &fs::RootFs, dir: &Path, journal: &Journal) -> Result<(), String> {
    let mut record = read_proposal(store, &journal.proposal_id)?;
    let hunks = journal.hunks();
    for hunk in &hunks {
        if let Some(row) = record.ledger.iter_mut().find(|row| row.id == hunk.id) {
            row.state = hunk.prior_state;
            row.decided_at =
                if hunk.prior_state.is_undecided() { None } else { hunk.prior_decided_at.clone() };
            if hunk.prior_state != HunkState::Accepted {
                row.landed_at = None;
            }
        }
    }
    record.comment_owed = false;
    record.decided_at = journal.prior_resolved_at.clone();
    ledger::resettle(&mut record);
    store.write_toml_atomic(at(dir, &record.id, RECORD_EXT), &record).map_err(|e| e.to_string())?;
    let verified = read_proposal(store, &record.id)?;
    let restored = hunks.iter().all(|hunk| {
        verified
            .ledger
            .iter()
            .find(|row| row.id == hunk.id)
            .is_none_or(|row| row.state == hunk.prior_state)
    });
    if !restored || verified.comment_owed {
        return Err("rollback not verified".to_string());
    }
    finish(store, dir, &record.id);
    Ok(())
}

/// PCP-FR-14: the journal and `.prior` go, the journal **last of all**, so a
/// folder holding a journal is always a folder with something still to finish.
pub(super) fn finish(store: &fs::RootFs, dir: &Path, proposal_id: &str) {
    let _ = store.delete_under(dir, format!("{proposal_id}.{PRIOR_EXT}"), false);
    let _ = store.delete_under(dir, format!("{proposal_id}.{JOURNAL_EXT}"), false);
}

/// PCP-FR-14: `comment_owed` is cleared only once the append has succeeded.
pub(super) fn clear_owed(
    store: &fs::RootFs,
    dir: &Path,
    proposal_id: &str,
) -> Result<PromptChangeProposal, String> {
    let mut record = read_proposal(store, proposal_id)?;
    if !record.comment_owed {
        return Ok(record);
    }
    record.comment_owed = false;
    store
        .write_toml_atomic(at(dir, proposal_id, RECORD_EXT), &record)
        .map_err(|e| e.to_string())?;
    Ok(record)
}

/// PCP-FR-14 / PCP-FR-16: append the decision comment under the ids the journal
/// minted, so a repeat contributes nothing a second time (CMS-FR-06).
///
/// The resolution the conversation may since have taken is deliberately not
/// consulted: it was checked before the transaction began, and the transaction
/// has committed.
pub(super) fn append_decision<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    journal: &Journal,
    thread_artifact: &str,
    discussion: bool,
) -> Result<(), String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let thread = comments::append_decision_comment_event(
        store,
        thread_ref(thread_artifact, discussion),
        &journal.thread_id,
        journal.event_id.clone(),
        journal.comment_id.clone(),
        journal.comment_body.clone(),
        comments::Stamp { by: &journal.comment_by, at: &now_rfc3339() },
    )?;
    // AGC-FR-31 / CTA-FR-RUVS: the author's decision is a human-authored
    // comment, so it retires this conversation's offer to retry a failed turn.
    crate::agent_conversations::retire_recoverable_for_human_comment(app, &journal.thread_id);
    // CMS-FR-51: the decision's own comment reaches the conversation's surface.
    comments::emit_discussion_changed(app, &thread);
    Ok(())
}
