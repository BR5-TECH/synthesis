//! Taking back the last acceptance of a prompt change proposal
//! (`PCP-prompt-change-proposals.md` PCP-FR-NTEQ, PCP-FR-IYQE, PCP-FR-GKKM,
//! PCP-FR-SEAY, PCP-FR-DVWF).
//!
//! Each acceptance keeps the text that the file had before it. An undo writes
//! that text through the transaction of an acceptance, so it has the same commit
//! point and the same recovery.

use super::*;
use crate::conversation::DecisionContext;

/// PCP-FR-DVWF: how long a kept acceptance stays.
const KEPT_SECONDS: u64 = 7 * 24 * 60 * 60;

/// PCP-FR-IYQE: the `<proposal-id>.undo` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptAcceptance {
    /// When the acceptance landed, RFC 3339 UTC.
    created_at: String,
    /// The checksum of the file as the acceptance wrote it.
    file_sha256: String,
    /// The hunks that it accepted, in order.
    hunks: Vec<String>,
    /// The whole text of the file before it. Empty where the hunks waited for the
    /// start of a task, which had no file (EDN-FR-VERN).
    prior: String,
    /// EDN-FR-TMEN: where the file is. Absent in what an older build kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landed_at: Option<LandedAt>,
}

fn read_kept(store: &fs::RootFs, dir: &Path, proposal_id: &str) -> Option<KeptAcceptance> {
    store.read_toml::<KeptAcceptance>(at(dir, proposal_id, UNDO_EXT)).ok()
}

/// PCP-FR-IYQE, PCP-FR-DVWF: after the commit point of an operation, keep what
/// its undo needs, or remove the kept acceptance where the operation was the
/// undo.
///
/// A failure costs the author the undo and never the acceptance, which has
/// landed.
pub(super) fn settle_undo<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    dir: &Path,
    journal: &Journal,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let id = &journal.proposal_id;
    if journal.undo {
        let _ = store.delete_under(dir, format!("{id}.{UNDO_EXT}"), false);
        return;
    }
    // A reconciliation can come here again after `.prior` is gone.
    if read_kept(store, dir, id).is_some_and(|kept| {
        kept.created_at == journal.created_at && kept.file_sha256 == journal.candidate_sha256
    }) {
        return;
    }
    let kept = store.read_text(at(dir, id, PRIOR_EXT)).and_then(|prior| {
        let kept = KeptAcceptance {
            created_at: journal.created_at.clone(),
            file_sha256: journal.candidate_sha256.clone(),
            hunks: journal.hunks().into_iter().map(|hunk| hunk.id).collect(),
            prior,
            landed_at: journal.landed_at.clone(),
        };
        store.write_toml_atomic(at(dir, id, UNDO_EXT), &kept)
    });
    if let Err(error) = kept {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "prompt change acceptance not kept for an undo",
            log_fields! { "proposalId" => id, "error" => error.to_string() },
        );
    }
}

/// EDN-FR-VERN: keep an acceptance whose hunks wait for the start of a task.
pub(super) fn keep_waiting(
    store: &fs::RootFs,
    dir: &Path,
    proposal_id: &str,
    hunks: &[&str],
    landed_at: &LandedAt,
) -> Result<(), String> {
    let kept = KeptAcceptance {
        created_at: now_rfc3339(),
        file_sha256: String::new(),
        hunks: hunks.iter().map(|id| id.to_string()).collect(),
        prior: String::new(),
        landed_at: Some(landed_at.clone()),
    };
    store.write_toml_atomic(at(dir, proposal_id, UNDO_EXT), &kept).map_err(|e| e.to_string())
}

/// EDN-FR-VERN: whether the kept hunks still wait for the start of a task.
fn waits(kept: &KeptAcceptance) -> bool {
    let landed = kept.landed_at.as_ref().map(|landed| &landed.destination);
    matches!(landed, Some(EditDestination::TaskStart { .. }))
}

/// PCP-FR-GKKM: whether the file is the one that the kept acceptance wrote.
fn file_is_kept_one(root: &fs::RootFs, artifact_id: &str, kept: &KeptAcceptance) -> bool {
    fs::resolve_under(root.path(), artifact_id)
        .ok()
        .and_then(|path| root.sha256_file(path).ok())
        .is_some_and(|now| now == kept.file_sha256)
}

/// PCP-FR-GKKM: whether the file holds an open proposal other than this one.
fn another_is_open(store: &fs::RootFs, record: &PromptChangeProposal) -> bool {
    pending_for(store, &record.artifact_id).is_some_and(|open| open.id != record.id)
}

/// PCP-FR-NTEQ: the proposal as a command or an event gives it: with the hunks
/// of its last acceptance, while an undo of it would not be refused.
pub(crate) fn served<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    record: &PromptChangeProposal,
) -> PromptChangeProposal {
    let undoable = || {
        let kept = read_kept(store, &proposals_dir(store).ok()?, &record.id)?;
        // A hunk that is open again has no acceptance to take back.
        let accepted =
            |row: &HunkLedgerRow| row.state == HunkState::Accepted && kept.hunks.contains(&row.id);
        let open = !record.comment_owed
            && record.ledger.iter().any(accepted)
            && (waits(&kept) || file_stands(app, &record.artifact_id, &kept))
            && !another_is_open(store, record);
        open.then_some(kept.hunks)
    };
    PromptChangeProposal {
        undoable: undoable(),
        elsewhere: elsewhere(app, record),
        ..record.clone()
    }
}

/// EDN-FR-HICV: the place of the hunk that was accepted last, where that is not the
/// active worktree.
fn elsewhere<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    record: &PromptChangeProposal,
) -> Option<LandedAt> {
    use crate::project::OpenProject as _;
    let accepted = record.ledger.iter().filter(|row| row.state == HunkState::Accepted);
    let last = accepted.max_by(|a, b| a.decided_at.cmp(&b.decided_at))?;
    let landed = last.landed_at.as_ref()?;
    let root = app.open_project_state()?.require_root().ok()?;
    let place = edit_destination::root_of(app, &root, &landed.destination);
    (!place.is_some_and(|p| p.path() == root.path())).then(|| landed.clone())
}

/// PCP-FR-SEAY: the body of the decision comment of an undo.
fn undo_body(path: &str, hunks: usize) -> String {
    let waits = match hunks {
        1 => "1 edit waits for a decision again.".to_string(),
        n => format!("{n} edits wait for a decision again."),
    };
    format!("Undid the accepted change to `{path}`. {waits}")
}

/// PCP-FR-GKKM: whether the file at the place of the kept acceptance is the one that
/// it wrote.
fn file_stands<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    artifact_id: &str,
    kept: &KeptAcceptance,
) -> bool {
    use crate::project::OpenProject as _;
    let root = app.open_project_state().and_then(|project| project.require_root().ok());
    let place = |root: fs::RootFs| match &kept.landed_at {
        Some(landed) => edit_destination::root_of(app, &root, &landed.destination),
        None => Some(root),
    };
    root.and_then(place).is_some_and(|root| file_is_kept_one(&root, artifact_id, kept))
}

/// PCP-FR-RDSM, PCP-FR-SEAY: the main branch write check of an undo.
fn require_write_at<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    target: &Target,
) -> Result<(), String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    edit_destination::require_write(app, target, "undo_prompt_change_acceptance")
}

/// PCP-FR-NTEQ, PCP-FR-GKKM, PCP-FR-SEAY: write the text that the file had
/// before the last acceptance, and move the hunks of that acceptance back to
/// `pending`. A refusal writes nothing.
pub(super) fn undo_acceptance<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    by: &Participant,
    tracker: &ContentTracker,
    // PCP-FR-TFQW: whether the undo appends its decision comment.
    tells: bool,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let held = read_proposal(store, proposal_id)?;
    // PCP-FR-14: as for a decision, refused while an acceptance runs.
    if is_accepting(proposal_id) {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    }
    let _guard = artifact_lock(&held.artifact_id);
    reconcile_locked(app, root, store, proposal_id)?;
    let record = read_proposal(store, proposal_id)?;
    refuse_while_owed(store, proposal_id)?;

    let dir = ensure_folder(store)?;
    let kept = read_kept(store, &dir, proposal_id).ok_or(ERR_NOTHING_TO_UNDO)?;
    let hunks: Vec<JournalHunk> = record
        .ledger
        .iter()
        .filter(|row| kept.hunks.contains(&row.id) && row.state == HunkState::Accepted)
        .map(|row| JournalHunk {
            id: row.id.clone(),
            prior_state: row.state,
            prior_decided_at: row.decided_at.clone(),
        })
        .collect();
    let (first, more) = hunks.split_first().ok_or(ERR_NOTHING_TO_UNDO)?;
    // PCP-FR-GKKM: a place that is gone holds no file that this can write.
    let target = reconcile::target_of_landed(app, root, kept.landed_at.as_ref())
        .or_else(|| waits(&kept).then(|| Target::at_start("", "")))
        .ok_or(ERR_FILE_CHANGED)?;
    let file = target.root().filter(|_| !waits(&kept));
    if !waits(&kept) && !file.is_some_and(|f| file_is_kept_one(f, &record.artifact_id, &kept)) {
        return Err(ERR_FILE_CHANGED.to_string());
    }
    if another_is_open(store, &record) {
        return Err(ERR_PROPOSAL_PENDING.to_string());
    }

    let (thread_artifact, discussion) = locate_thread(root, store, &record.thread_id)?;
    // PCP-FR-16: checked before anything is written.
    if comments::thread_at(store, thread_ref(&thread_artifact, discussion), &record.thread_id)?
        .resolved
    {
        return Err(comments::ERR_DISCUSSION_RESOLVED.to_string());
    }
    let Some(_slot) = try_acceptance_slot(proposal_id) else {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    };
    let Some(file_root) = file else {
        // EDN-FR-VERN: no file holds the hunks, so nothing is written.
        let body = tells.then(|| undo_body(&record.path, hunks.len()));
        let of_undo = hunks.iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        let thread = (thread_artifact.as_str(), discussion);
        return waiting::reopen(app, store, &record, &of_undo, thread, by, body);
    };
    require_write_at(app, &target)?;
    let any_diagram = hunks.iter().any(|hunk| hunk_is_diagram(&record, Some(&hunk.id)));
    let artifact_path = require_proposable_artifact(file_root, &record.artifact_id, any_diagram)?;

    let journal = Journal {
        operation_id: new_note_id(),
        proposal_id: record.id.clone(),
        artifact_id: record.artifact_id.clone(),
        path: record.path.clone(),
        prior_sha256: String::new(),
        candidate_sha256: fs::sha256_bytes(normalise_for_write(file_root, &kept.prior).as_bytes()),
        comment_id: new_note_id(),
        event_id: new_note_id(),
        thread_id: record.thread_id.clone(),
        comment_body: undo_body(&record.path, hunks.len()),
        created_at: now_rfc3339(),
        hunk_id: Some(first.id.clone()),
        prior_state: first.prior_state,
        prior_decided_at: first.prior_decided_at.clone(),
        // PCP-FR-SEAY: an undo always owes its comment.
        resolves: tells,
        comment_by: by.clone(),
        more: more.to_vec(),
        undo: true,
        prior_resolved_at: record.decided_at.clone(),
        landed_at: Some(target.landed.clone()),
    };
    let mut decided = record.clone();
    for row in decided.ledger.iter_mut().filter(|row| hunks.iter().any(|h| h.id == row.id)) {
        row.state = journal.settled_state();
        row.decided_at = None;
        row.landed_at = None;
    }
    ledger::resettle(&mut decided);
    decided.comment_owed = tells;
    let transaction = Transaction {
        dir: &dir,
        target: &target,
        artifact_path: &artifact_path,
        record: &record,
        decided: &decided,
        candidate: &kept.prior,
        journal,
        thread_artifact: &thread_artifact,
        discussion,
        stopped: None,
    };
    commit(app, store, transaction, tracker)
}

/// PCP-FR-DVWF: remove each kept acceptance that is older than
/// [`KEPT_SECONDS`], or that does not read.
pub(super) fn sweep_old_undo<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &fs::RootFs,
    dir: &Path,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    // Every stamp has one format in UTC, so the text order is the order of time.
    let oldest = crate::notes::format_rfc3339_utc(now.saturating_sub(KEPT_SECONDS) as i64);
    let mut removed = 0;
    for entry in store.list_dir(dir).unwrap_or_default() {
        let Some(id) = entry.name.strip_suffix(&format!(".{UNDO_EXT}")) else { continue };
        let fresh = read_kept(store, dir, id).is_some_and(|kept| kept.created_at >= oldest);
        if !fresh && store.delete_under(dir, &entry.name, false).is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "old prompt change acceptances removed",
            log_fields! { "removed" => removed },
        );
    }
}

/// PCP-FR-NTEQ: `"undo prompt change acceptance (proposal_id)"`. `decided_at` says
/// where the author decided (CTL-FR-FCTC).
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn undo_prompt_change_acceptance<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    proposal_id: String,
    decided_at: Option<DecisionContext>,
    store: State<'_, GlobalSettingsStore>,
    project: crate::project_scope::Scoped<'_, ProjectState>,
    tracker: crate::project_scope::Scoped<'_, ContentTracker>,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let root = require_root(&project)?;
    let repo_store = require_store(&project)?;
    // CMS-FR-12 / PCP-FR-16: resolved before anything is written.
    let by = comments::acting_participant(&store, &project)?;
    let taken_back = proposals_dir(&repo_store)
        .ok()
        .and_then(|dir| read_kept(&repo_store, &dir, &proposal_id))
        .map_or(0, |kept| kept.hunks.len());
    let outcome = undo_acceptance(&app, &root, &repo_store, &proposal_id, &by, &tracker, true)
        .inspect_err(|e| log_refusal(&app, "undo_acceptance", e));
    // The file holds the prior text also where the decision comment is still owed.
    let path = match &outcome {
        Ok(done) => Some(done.proposal.path.clone()),
        Err(e) if e == ERR_ACCEPTANCE_INCOMPLETE => {
            read_proposal(&repo_store, &proposal_id).ok().map(|proposal| proposal.path)
        }
        Err(_) => None,
    };
    if let Some(path) = path {
        crate::conversation::edits::record_edits_undone(&app, &path, taken_back, decided_at);
    }
    outcome
}
