//! The operations the frontend invokes about a draft's proposed changes
//! (`DCP-draft-change-proposals.md` contract surface).
//!
//! Every one of these is argument-shuffling around the decision engine in the
//! parent module: resolve the project's root, resolve the acting participant,
//! call in, log what refused. They are here rather than there so the engine —
//! the anchoring, the ledger, the transaction it delegates — is read without
//! the Tauri plumbing wrapped around it.

use tauri::State;

use crate::comments;
use crate::conversation::edits::{accepted_in_batch, record_edits, EditsDecided};
use crate::conversation::{DecisionContext, DecisionSubject, Place, SubjectKind};
use crate::drafts;
use crate::fs;
use crate::global_settings::GlobalSettingsStore;
use crate::logging::LogSink;
use crate::project::ProjectState;

use super::*;

/// DCP-FR-RKBE: an edit of a diagram hunk, whose source is not the author's to
/// edit.
pub const ERR_HUNK_NOT_EDITABLE: &str = "hunk_not_editable";

/// DCP-FR-09 / DCP-FR-28: every proposal the draft holds, after the draft's
/// acceptance journal has been reconciled — so no proposal is ever reported in a
/// state the journal has not yet settled.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_draft_change_proposals<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    draft_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<DraftChangeProposal>, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root()?;
    let repo_store = project.require_store()?;
    crate::draft_history::reconcile(&app, &root, &repo_store, &draft_id)?;
    list_proposals_impl(&root, &draft_id)
}

/// DCP-FR-10: the proposal's hunks and their placements, for a review about to
/// render them.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_draft_change_proposal_hunks(
    proposal_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<ProposalHunks, String> {
    let root = project.require_synthesis_root()?;
    load_hunks_impl(&root, &proposal_id)
}

/// a turn (DCR-FR-15).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_draft_change_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let place = decided_at.into();
    let verdict =
        Verdict { decision: Decision::Accept, hunk: Some(&hunk_id), feedback: feedback.as_deref() };
    decide_hunk(app, proposal_id, verdict, place, store, project)
}

/// DCP-FR-DRYI: accept the named changes, in order, as one acceptance: one
/// prompt write, one History version, and one event.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_draft_change_hunks<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_ids: Vec<String>,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root()?;
    let repo_store = project.require_store()?;
    let by = comments::acting_participant(&store, &project)?;
    let outcome = accept_hunks_in_process(
        &app,
        &root,
        &repo_store,
        &proposal_id,
        &hunk_ids,
        feedback.as_deref(),
        &by,
    )
    .inspect_err(|e| log_refusal(&app, "accept_hunks", e))?;
    crate::logging::log_info(
        &app,
        &BUFFER,
        &[crate::logging::Domain::Backend],
        "draft change hunks accepted as one batch",
        crate::log_fields! {
            "proposalId" => &proposal_id,
            "asked" => hunk_ids.len(),
            "accepted" => outcome.proposal.counts.accepted,
            "stoppedAt" => outcome.stopped.as_ref().map(|s| s.hunk_id.as_str()).unwrap_or(""),
            "stoppedBy" => outcome.stopped.as_ref().map(|s| s.error.as_str()).unwrap_or(""),
        },
    );
    let stopped = outcome.stopped.as_ref().map(|s| s.hunk_id.as_str());
    let count = accepted_in_batch(&hunk_ids, stopped);
    record_decided(&app, &root, &outcome.proposal, (true, Some(count)), decided_at.into());
    Ok(outcome)
}

/// DCP-FR-14: reject one change, writing nothing into the draft.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn reject_draft_change_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let place = decided_at.into();
    let verdict = Verdict {
        decision: Decision::Decline,
        hunk: Some(&hunk_id),
        feedback: feedback.as_deref(),
    };
    decide_hunk(app, proposal_id, verdict, place, store, project)
}

/// CTL-FR-JIAA `edits`: the entry of one act of the author on a proposal. A tool
/// of the agent decides through the in-process functions and writes none.
fn record_decided<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    proposal: &DraftChangeProposal,
    (accepted, count): (bool, Option<usize>),
    place: Place,
) {
    let name = drafts::read_draft_record(root, &proposal.draft_id)
        .map_or_else(|_| "a change".to_string(), |record| record.name);
    let edits = EditsDecided {
        subject: DecisionSubject::new(SubjectKind::File, &proposal.draft_id, name),
        accepted,
        count,
        asked_in: (&proposal.thread_id, &proposal.comment_id),
        place,
    };
    record_edits(app, edits);
}

/// The shared body of the two hunk decisions.
///
/// DCP-FR-LAWR: the command resolves the root, the store, and the author, and
/// then calls the same in-process function that `decide_draft_changes` calls.
fn decide_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    verdict: Verdict<'_>,
    place: Place,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root()?;
    let repo_store = project.require_store()?;
    let by = comments::acting_participant(&store, &project)?;
    let accepted = matches!(verdict.decision, Decision::Accept);
    let outcome = decide_hunk_in_process(&app, &root, &repo_store, &proposal_id, verdict, &by)?;
    record_decided(&app, &root, &outcome.proposal, (accepted, Some(1)), place);
    Ok(outcome)
}

/// DCP-FR-PWSF: hold one change for discussion, or release it.
///
/// A held change is **undecided**, so it still occupies the draft's one slot —
/// a change the author is talking about is one they have not decided.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_draft_change_hunk_discussing<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    discussing: bool,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DraftChangeProposal, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root()?;
    hold_hunk_in_process(&app, &root, &proposal_id, &hunk_id, discussing)
}

/// DCP-FR-25: the author's own text over one undecided change.
///
/// It writes exactly one file — the hunk document — and is not a change to the
/// draft: nothing under `files/` moves and `updated_at` stays where it was.
/// DCP-FR-25: the author's own text over one undecided change.
///
/// It writes exactly one file — the hunk document — and is not a change to the
/// draft: nothing under `files/` moves and `updated_at` stays where it was.
pub fn edit_hunk_impl(
    root: &fs::RootFs,
    proposal_id: &str,
    hunk_id: &str,
    after: &str,
    baseline_checksum: &str,
) -> Result<CandidateSaved, String> {
    // The draft is named before the lock, because the lock is per draft and
    // there is no way to name it otherwise. Everything the write is checked
    // against is read again inside it.
    let (draft_id, _) = find_proposal(root, proposal_id).ok_or(ERR_PROPOSAL_NOT_FOUND)?;
    let _guard = draft_lock(&draft_id);
    let dir = drafts::draft_proposals_dir(root, &draft_id)?;
    // DCP-FR-NKTB: the record this write builds on is the record as it stands
    // now. Written back from a copy read before the lock, an edit would silently
    // discard a decision recorded against a sibling change in the meantime.
    let mut record =
        find_proposal(root, proposal_id).map(|(_, r)| r).ok_or(ERR_PROPOSAL_NOT_FOUND)?;
    let prompt = prompt_of(root, &draft_id);
    backfill_legacy_ledger(root, &dir, &mut record, &prompt);

    let (mut doc, legacy) = read_hunk_document(root, &dir, proposal_id, &prompt)?;
    // DCP-FR-QLMH: a legacy proposal's text is not editable — the surface says
    // so rather than offering an edit that could not be written back. Checked
    // before the ledger, so it is refused as what it is rather than as a change
    // nobody can find.
    if legacy {
        return Err(ERR_WRITE_FAILED.to_string());
    }
    let row = record.ledger.iter().find(|row| row.id == hunk_id).ok_or(ERR_HUNK_NOT_FOUND)?;
    // DCP-FR-RKBE: the source of a diagram hunk is not the author's to edit.
    // Nothing is written and no event is emitted.
    if row.diagram || doc.find(hunk_id).is_some_and(|h| h.diagram) {
        return Err(ERR_HUNK_NOT_EDITABLE.to_string());
    }
    // DCP-FR-MKIM: a withdrawn change is not the author's to shape.
    if row.state == hunks::HunkState::Withdrawn {
        return Err(ERR_HUNK_WITHDRAWN.to_string());
    }
    // DCP-FR-26: a change is the author's to shape only while the decision it is
    // for is still owed.
    if !row.state.is_undecided() {
        return Err(ERR_HUNK_ALREADY_DECIDED.to_string());
    }
    // DCP-FR-27: checked before anything is written, so a stale edit leaves the
    // change byte-for-byte as it was and the caller resolves the divergence.
    if doc.checksum() != baseline_checksum {
        return Err(ERR_CANDIDATE_STALE.to_string());
    }
    let slot = doc.hunks.iter_mut().find(|h| h.id == hunk_id).ok_or(ERR_HUNK_NOT_FOUND)?;
    slot.after = (!after.is_empty()).then(|| after.to_string());
    let checksum = doc.checksum();
    root.write_text_atomic(hunks_path(&dir, proposal_id), &doc.to_toml())
        .map_err(|_| ERR_WRITE_FAILED.to_string())?;
    // DRS-FR-WYIN / DRS-FR-JDRY: a proposal is private draft storage. The
    // ignore file keeps it out of Git, and no commit names it.
    drafts::git_storage::ensure_private_ignored(root);

    // DCP-FR-25: the flag describes the text, so an edit restoring the agent's
    // own words clears it again.
    if let Some(row) = record.ledger.iter_mut().find(|row| row.id == hunk_id) {
        row.edited = true;
    }
    record.candidate_edited = record.ledger.iter().any(|row| row.edited);
    let _ = root.write_toml_atomic(record_path(&dir, proposal_id), &record);
    // DCP-FR-26: no event — the proposal's state is exactly what it was.
    Ok(CandidateSaved { checksum })
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn edit_draft_change_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    after: String,
    baseline_checksum: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<CandidateSaved, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root()?;
    edit_hunk_impl(&root, &proposal_id, &hunk_id, &after, &baseline_checksum)
        .inspect_err(|e| log_refusal(&app, "edit_hunk", e))
}

#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decline_draft_change_proposal<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<DecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = project.require_synthesis_root()?;
    let repo_store = project.require_store()?;
    let by = comments::acting_participant(&store, &project)?;
    let Decided { proposal, comment_id, origin_kind, comment_failed } = decide(
        &app,
        &root,
        &repo_store,
        &proposal_id,
        Verdict { decision: Decision::Decline, hunk: None, feedback: feedback.as_deref() },
        &by,
    )
    .inspect_err(|e| log_refusal(&app, "decline", e))?;
    if let Some(reason) = comment_failed {
        log_refusal(&app, "decline_comment", &reason);
    }
    // DCP-FR-14: nothing was written into the draft, so no `drafts-changed`.
    announce(&app, &BUFFER, &proposal, ProposalChangeCause::Decided);
    record_decided(&app, &root, &proposal, (false, None), decided_at.into());
    Ok(DecisionOutcome { proposal, comment_id, origin_kind, stopped: None })
}
