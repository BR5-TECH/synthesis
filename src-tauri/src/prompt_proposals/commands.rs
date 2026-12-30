//! The Tauri commands, the event, and the logging of prompt change proposals.

use super::*;
use crate::conversation::edits::{accepted_in_batch, record_edits, EditsDecided};
use crate::conversation::{DecisionContext, DecisionSubject, Place};
use crate::project_scope::events::EmitToProject;

// ---------------------------------------------------------------------------
// Tauri commands, the event, and logging
// ---------------------------------------------------------------------------

/// PCP-FR-17: a proposal was recorded, a hunk of it decided, held, or revised.
///
/// Kebab-case for the reason every event in this application is: Tauri rejects
/// the rest of the character set at `emit`, leaving a channel that is silently
/// dead in production.
pub const PROMPT_PROPOSALS_CHANGED: &str = "prompt-change-proposals-changed";

/// PCP-FR-17: which of the things the event is about. A subscriber reads it to
/// tell an update from a decision, a hold, or a reconciliation (PCR-FR-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptProposalChangeCause {
    Recorded,
    Updated,
    Decided,
    Held,
    Reconciled,
}

impl PromptProposalChangeCause {
    fn as_str(self) -> &'static str {
        match self {
            PromptProposalChangeCause::Recorded => "recorded",
            PromptProposalChangeCause::Updated => "updated",
            PromptProposalChangeCause::Decided => "decided",
            PromptProposalChangeCause::Held => "held",
            PromptProposalChangeCause::Reconciled => "reconciled",
        }
    }
}

/// What the event carries (PCP-FR-17): the artifact, the whole proposal as it
/// then stood, so a consumer redraws from the payload without a read of its
/// own, and the cause.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptProposalsChanged {
    pub artifact_id: String,
    pub proposal: PromptChangeProposal,
    pub cause: PromptProposalChangeCause,
}

/// PCP-FR-17 / PCP-FR-28: announce the change and record it.
///
/// Best-effort on the emit: a proposal that was written must not be reported as
/// failed because the notification of it could not be delivered.
pub fn announce<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    buffer: &'static LogBuffer,
    proposal: &PromptChangeProposal,
    cause: PromptProposalChangeCause,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // RCN-FR-MYZI: a decision can close an `hld_hunk` finding.
    crate::factory::reconcile::on_proposal_changed(app, &proposal.id);
    let _ = app.emit_project(
        PROMPT_PROPOSALS_CHANGED,
        PromptProposalsChanged {
            artifact_id: proposal.artifact_id.clone(),
            proposal: served(app, store, proposal),
            cause,
        },
    );
    // PCP-FR-28: the artifact, the proposal, the path, and the outcome — and
    // never the proposed text, the artifact's current text, the rationale, or
    // any feedback, all of which are material a model or an author composed.
    logging::log_info(
        app,
        buffer,
        &[Domain::Backend],
        "prompt change proposal changed",
        log_fields! {
            "artifactId" => &proposal.artifact_id,
            "proposalId" => &proposal.id,
            "path" => &proposal.path,
            "state" => proposal.state.as_str(),
            "pending" => proposal.counts.pending,
            "accepted" => proposal.counts.accepted,
            "rejected" => proposal.counts.rejected,
            "discussing" => proposal.counts.discussing,
            "withdrawn" => proposal.counts.withdrawn,
            "cause" => cause.as_str(),
        },
    );
}

/// PCP-FR-28: one `WARN` naming what refused and why.
pub(super) fn log_refusal<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &'static str,
    reason: &str,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "prompt change proposal refused",
        log_fields! { "operation" => operation, "reason" => reason },
    );
}

/// PCP-FR-28: a `WARN` for each acceptance outcome a reader has to be able to
/// find afterwards — a rollback, a reconciliation that settled a transaction it
/// found unfinished, and a comment left owed.
///
/// The reason is this module's own fixed prose or a typed error, never the
/// proposed text, the artifact's text, the rationale, or any feedback.
pub(super) fn log_recovery<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    outcome: &'static str,
    record: &PromptChangeProposal,
    reason: &str,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "prompt change acceptance reconciled",
        log_fields! {
            "artifactId" => &record.artifact_id,
            "proposalId" => &record.id,
            "path" => &record.path,
            "outcome" => outcome,
            "reason" => reason,
        },
    );
}

/// The repository machine store the conversation half of a decision is written
/// into (`CMS-comments-storage.md` CMS-FR-01).
/// RMS-FR-HAJC: the store's own refusal, passed through rather than rewritten
/// as "no project open" — a project *is* open, and the two are different things
/// for the surface to say.
pub(super) fn require_store(project: &ProjectState) -> Result<fs::RootFs, String> {
    project.require_store()
}

pub(super) fn require_root(project: &ProjectState) -> Result<fs::RootFs, String> {
    project.require_root().map_err(|_| ERR_NO_PROJECT_OPEN.to_string())
}

/// PCP-FR-10 / PCP-FR-14: every proposal the artifact holds, after any
/// interrupted transaction has been settled — so no proposal is ever reported in
/// a state a journal has not yet resolved.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn list_prompt_change_proposals<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    artifact_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<Vec<PromptChangeProposal>, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = require_root(&project)?;
    let repo_store = require_store(&project)?;
    // Best-effort: a reconciliation that cannot settle leaves the record reading
    // whatever it reads, which is `pending` for an uncommitted transaction —
    // and a list that refused would leave every surface with no proposals at all
    // (PCR-FR-27).
    for record in list_proposals_impl(&repo_store, &artifact_id) {
        waiting::reopen_orphans(&app, &repo_store, &record);
        let _ = reconcile(&app, &root, &repo_store, &record.id);
    }
    Ok(list_proposals_impl(&repo_store, &artifact_id)
        .iter()
        .map(|p| served(&app, &repo_store, p))
        .collect())
}

/// PCP-FR-LDHK: the proposal's hunks and their placements against the file as
/// it stands, for a review about to render them.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn load_prompt_change_proposal_hunks(
    proposal_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PromptProposalHunks, String> {
    let (root, store) = (require_root(&project)?, require_store(&project)?);
    load_hunks_impl(&root, &store, &proposal_id)
}

/// EDN-FR-FWKY, EDN-FR-QCMQ: the place of an accept, after its main branch write
/// check: the one that the caller names, else the one of the proposal.
pub(crate) fn target_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    named: Option<EditDestination>,
    operation: &'static str,
) -> Result<Target, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let resolve = || {
        let destination = match named {
            // EDN-FR-TSRK: the task can have started since the author read the line.
            Some(destination) => edit_destination::settled(app, destination),
            None => {
                let record = read_proposal(store, proposal_id)?;
                let found = edit_destination::destinations_of(app, root, store, Some(&record));
                found.selected.ok_or(edit_destination::ERR_DESTINATION_REQUIRED)?.destination
            }
        };
        let target = edit_destination::target_of(app, root, &destination)?;
        // EDN-FR-PHMD: the author can read the line before the merge, and accept after it.
        if target.stream_id().is_some_and(|id| edit_destination::is_merged(app, id)) {
            return Err(edit_destination::ERR_DESTINATION_MISSING.to_string());
        }
        // PCP-FR-RDSM: before the file is written.
        edit_destination::require_write(app, &target, operation)?;
        Ok(target)
    };
    resolve().inspect_err(|e: &String| log_refusal(app, operation, e.lines().next().unwrap_or("")))
}

/// The shared body of the hunk decisions and the decline.
#[allow(clippy::too_many_arguments)] // Each is a Tauri state or an argument of the command.
fn decide_command<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &'static str,
    proposal_id: &str,
    hunk: Option<&str>,
    decision: Decision,
    feedback: Option<&str>,
    store: &GlobalSettingsStore,
    project: &ProjectState,
    tracker: &ContentTracker,
    decided_at: Option<DecisionContext>,
    destination: Option<EditDestination>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = require_root(project)?;
    let repo_store = require_store(project)?;
    // CMS-FR-12 / PCP-FR-16: resolved before anything is written, so a decision
    // that cannot be attributed changes neither the file nor the record.
    let by = comments::acting_participant(store, project)?;
    let target = match decision {
        Decision::Accept => {
            Some(target_for(app, &root, &repo_store, proposal_id, destination, operation)?)
        }
        Decision::Decline => None,
    };
    let request =
        DecisionRequest { proposal_id, decision, hunk, feedback, by: &by, target: target.as_ref() };
    let outcome = decide_in_process(app, operation, &root, &repo_store, request, tracker)?;
    // CTL-FR-XMCN: here and not in `decide_in_process`, which a tool of the agent
    // calls too.
    let accepted = matches!(decision, Decision::Accept);
    record_decided(app, &outcome, (accepted, hunk.map(|_| 1)), decided_at.into());
    Ok(outcome)
}

/// CTL-FR-JIAA `edits`: the entry of one act of the author on a proposal. In a
/// Factory discussion the application also asks the agent of the slot to answer the
/// decision comment (FDS-FR-IWBN).
pub(super) fn record_decided<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    outcome: &PromptDecisionOutcome,
    (accepted, count): (bool, Option<usize>),
    place: Place,
) {
    let proposal = &outcome.proposal;
    let edits = EditsDecided {
        subject: DecisionSubject::file(&proposal.path),
        accepted,
        count,
        asked_in: (&proposal.thread_id, &proposal.comment_id),
        place,
    };
    record_edits(app, edits);
    if let Some(comment_id) = &outcome.comment_id {
        let routing = crate::factory::discussions::routing::route_decision;
        routing(app, &proposal.thread_id, comment_id);
    }
}

/// PCP-FR-MXSB: the decision a command and `decide_prompt_changes` share, once
/// the root, the store, and the author are resolved.
pub(super) fn decide_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &'static str,
    root: &fs::RootFs,
    repo_store: &fs::RootFs,
    request: DecisionRequest<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let proposal_id = request.proposal_id;
    let hunk = request.hunk;
    let outcome = decide(app, root, repo_store, request, tracker)
        .inspect_err(|e| log_refusal(app, operation, e))?;
    // PCP-FR-28: the decision and its shape, never the feedback. DEBUG, because
    // `announce` has already recorded the proposal's new state at INFO.
    logging::log_debug(
        app,
        &BUFFER,
        &[Domain::Backend],
        "prompt change hunk decided",
        log_fields! {
            "operation" => operation,
            "proposalId" => proposal_id,
            "hunkId" => hunk.unwrap_or(""),
            "resolved" => outcome.resolved,
            "state" => outcome.proposal.state.as_str(),
        },
    );
    Ok(outcome)
}

/// PCP-FR-ZQAH: accept one hunk, writing the file through the artifact's own
/// save path inside the one-commit-point transaction.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_prompt_change_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    destination: Option<EditDestination>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    tracker: crate::project_scope::Scoped<'_, ContentTracker>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    decide_command(
        &app,
        "accept_hunk",
        &proposal_id,
        Some(&hunk_id),
        Decision::Accept,
        feedback.as_deref(),
        &store,
        &project,
        &tracker,
        decided_at,
        destination,
    )
}

/// PCP-FR-ZIHB / PCP-FR-XTSA: accept the named hunks, in order, as one
/// acceptance: one transaction, one file write, and one event.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn accept_prompt_change_hunks<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_ids: Vec<String>,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    destination: Option<EditDestination>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    tracker: crate::project_scope::Scoped<'_, ContentTracker>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = require_root(&project)?;
    let repo_store = require_store(&project)?;
    let target = target_for(&app, &root, &repo_store, &proposal_id, destination, "accept_hunks")?;
    // CMS-FR-12 / PCP-FR-16: resolved before anything is written.
    let by = comments::acting_participant(&store, &project)?;
    let request = BatchRequest {
        proposal_id: &proposal_id,
        hunk_ids: &hunk_ids,
        feedback: feedback.as_deref(),
        by: &by,
        tells: true,
        target: &target,
    };
    let outcome = accept_batch(&app, &root, &repo_store, request, &tracker)
        .inspect_err(|e| log_refusal(&app, "accept_hunks", e))?;
    logging::log_info(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "prompt change hunks accepted as one batch",
        log_fields! {
            "proposalId" => &proposal_id,
            "asked" => hunk_ids.len(),
            "accepted" => outcome.proposal.counts.accepted,
            "stoppedAt" => outcome.stopped.as_ref().map(|s| s.hunk_id.as_str()).unwrap_or(""),
            "stoppedBy" => outcome.stopped.as_ref().map(|s| s.error.as_str()).unwrap_or(""),
            "resolved" => outcome.resolved,
        },
    );
    let stopped = outcome.stopped.as_ref().map(|s| s.hunk_id.as_str());
    let count = accepted_in_batch(&hunk_ids, stopped);
    record_decided(&app, &outcome, (true, Some(count)), decided_at.into());
    Ok(outcome)
}

/// PCP-FR-RJHN: reject one hunk, writing nothing into the file.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn reject_prompt_change_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    tracker: crate::project_scope::Scoped<'_, ContentTracker>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    decide_command(
        &app,
        "reject_hunk",
        &proposal_id,
        Some(&hunk_id),
        Decision::Decline,
        feedback.as_deref(),
        &store,
        &project,
        &tracker,
        decided_at,
        None,
    )
}

/// PCP-FR-HLDQ: hold one hunk for discussion, or release it. It decides
/// nothing.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn set_prompt_change_hunk_discussing<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    discussing: bool,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PromptChangeProposal, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    hold_in_process(&app, &require_store(&project)?, &proposal_id, &hunk_id, discussing)
}

/// PCP-FR-HLDQ / PCP-FR-MXSB: the hold a command and `decide_prompt_changes`
/// share.
pub(crate) fn hold_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    proposal_id: &str,
    hunk_id: &str,
    discussing: bool,
) -> Result<PromptChangeProposal, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let proposal = hold_hunk_impl(store, proposal_id, hunk_id, discussing)
        .inspect_err(|e| log_refusal(app, "hold_hunk", e))?;
    announce(app, store, &BUFFER, &proposal, PromptProposalChangeCause::Held);
    Ok(served(app, store, &proposal))
}

/// PCP-FR-EDTW: the author's own text over one undecided hunk. It is not a
/// change to the file and emits no event.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn edit_prompt_change_hunk<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    hunk_id: String,
    after: String,
    baseline_checksum: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PromptCandidateSaved, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let (root, store) = (require_root(&project)?, require_store(&project)?);
    let saved = edit_hunk_impl(&root, &store, &proposal_id, &hunk_id, &after, &baseline_checksum)
        .inspect_err(|e| log_refusal(&app, "edit_hunk", e))?;
    // PCP-FR-28: the proposal, the hunk, and the shape of the write — never
    // the author's text.
    logging::log_debug(
        &app,
        &BUFFER,
        &[Domain::Backend],
        "prompt change hunk edited",
        log_fields! {
            "proposalId" => &proposal_id,
            "hunkId" => &hunk_id,
            "bytes" => after.len(),
        },
    );
    Ok(saved)
}

/// PCP-FR-RJHN: decline the proposal — reject every undecided hunk at once,
/// writing nothing into the file.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn decline_prompt_change_proposal<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    feedback: Option<String>,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    tracker: crate::project_scope::Scoped<'_, ContentTracker>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    decide_command(
        &app,
        "decline",
        &proposal_id,
        None,
        Decision::Decline,
        feedback.as_deref(),
        &store,
        &project,
        &tracker,
        decided_at,
        None,
    )
}

/// PCP-FR-14: finish an acceptance whose decision comment is still owed.
///
/// It decides nothing itself: against a proposal that owes no comment it is a
/// no-op returning that proposal as it stands, and against one that was rolled
/// back it returns it `pending`. It is the operation the review's retry invokes
/// (PCR-FR-15), and it exists so an owed comment is reachable by a call rather
/// than only by whatever command the author happens to make next.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn complete_prompt_change_decision<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    project: crate::project_scope::Scoped<'_, ProjectState>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = require_root(&project)?;
    let repo_store = require_store(&project)?;
    complete_in_process(&app, &root, &repo_store, &proposal_id)
}

/// PCP-FR-14 / PCP-FR-MXSB: the completion a command and
/// `decide_prompt_changes` share.
pub(crate) fn complete_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    repo_store: &fs::RootFs,
    proposal_id: &str,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let held = read_proposal(repo_store, proposal_id)?;
    let _guard = artifact_lock(&held.artifact_id);
    let reconciled = reconcile_locked(app, root, repo_store, proposal_id)
        .inspect_err(|e| log_refusal(app, "complete", e))?;
    let record = read_proposal(repo_store, proposal_id)?;
    let (_, discussion) = locate_thread(root, repo_store, &record.thread_id)?;
    let comment_id = match &reconciled {
        Reconciliation::Settled { proposal_id: completed, comment_id }
            if completed == proposal_id =>
        {
            comment_id.clone()
        }
        _ => None,
    };
    let resolved = record.state != PromptProposalState::Pending;
    Ok(PromptDecisionOutcome {
        proposal: served(app, repo_store, &record),
        resolved,
        comment_id,
        origin_kind: origin_kind_of(discussion),
        stopped: None,
    })
}
