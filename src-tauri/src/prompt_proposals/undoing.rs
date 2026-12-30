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
    /// The whole text of the file before it.
    prior: String,
}

fn read_kept(root: &fs::RootFs, dir: &Path, proposal_id: &str) -> Option<KeptAcceptance> {
    root.read_toml::<KeptAcceptance>(at(dir, proposal_id, UNDO_EXT)).ok()
}

/// PCP-FR-IYQE, PCP-FR-DVWF: after the commit point of an operation, keep what
/// its undo needs, or remove the kept acceptance where the operation was the
/// undo.
///
/// A failure costs the author the undo and never the acceptance, which has
/// landed.
pub(super) fn settle_undo<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    dir: &Path,
    journal: &Journal,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let id = &journal.proposal_id;
    if journal.undo {
        let _ = root.delete_under(dir, format!("{id}.{UNDO_EXT}"), false);
        return;
    }
    // A reconciliation can come here again after `.prior` is gone.
    if read_kept(root, dir, id).is_some_and(|kept| {
        kept.created_at == journal.created_at && kept.file_sha256 == journal.candidate_sha256
    }) {
        return;
    }
    let kept = root.read_text(at(dir, id, PRIOR_EXT)).and_then(|prior| {
        let kept = KeptAcceptance {
            created_at: journal.created_at.clone(),
            file_sha256: journal.candidate_sha256.clone(),
            hunks: journal.hunks().into_iter().map(|hunk| hunk.id).collect(),
            prior,
        };
        root.write_toml_atomic(at(dir, id, UNDO_EXT), &kept)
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

/// PCP-FR-GKKM: whether the file is the one that the kept acceptance wrote.
fn file_is_kept_one(root: &fs::RootFs, artifact_id: &str, kept: &KeptAcceptance) -> bool {
    fs::resolve_under(root.path(), artifact_id)
        .ok()
        .and_then(|path| root.sha256_file(path).ok())
        .is_some_and(|now| now == kept.file_sha256)
}

/// PCP-FR-GKKM: whether the file holds an open proposal other than this one.
fn another_is_open(root: &fs::RootFs, record: &PromptChangeProposal) -> bool {
    pending_for(root, &record.artifact_id).is_some_and(|open| open.id != record.id)
}

/// PCP-FR-NTEQ: the proposal as a command or an event gives it: with the hunks
/// of its last acceptance, while an undo of it would not be refused.
pub(crate) fn served(root: &fs::RootFs, record: &PromptChangeProposal) -> PromptChangeProposal {
    let undoable = || {
        let kept = read_kept(root, &proposals_dir(root).ok()?, &record.id)?;
        let open = !record.comment_owed
            && file_is_kept_one(root, &record.artifact_id, &kept)
            && !another_is_open(root, record);
        open.then_some(kept.hunks)
    };
    PromptChangeProposal { undoable: undoable(), ..record.clone() }
}

/// PCP-FR-SEAY: the body of the decision comment of an undo.
fn undo_body(path: &str, hunks: usize) -> String {
    let waits = match hunks {
        1 => "1 edit waits for a decision again.".to_string(),
        n => format!("{n} edits wait for a decision again."),
    };
    format!("Undid the accepted change to `{path}`. {waits}")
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
    let held = read_proposal(root, proposal_id)?;
    // PCP-FR-14: as for a decision, refused while an acceptance runs.
    if is_accepting(proposal_id) {
        return Err(ERR_ACCEPTANCE_IN_PROGRESS.to_string());
    }
    let _guard = artifact_lock(&held.artifact_id);
    reconcile_locked(app, root, store, proposal_id)?;
    let record = read_proposal(root, proposal_id)?;
    refuse_while_owed(root, proposal_id)?;

    let dir = ensure_folder(root)?;
    let kept = read_kept(root, &dir, proposal_id).ok_or(ERR_NOTHING_TO_UNDO)?;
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
    if !file_is_kept_one(root, &record.artifact_id, &kept) {
        return Err(ERR_FILE_CHANGED.to_string());
    }
    if another_is_open(root, &record) {
        return Err(ERR_PROPOSAL_PENDING.to_string());
    }
    let any_diagram = hunks.iter().any(|hunk| hunk_is_diagram(&record, Some(&hunk.id)));
    let artifact_path = require_proposable_artifact(root, &record.artifact_id, any_diagram)?;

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

    let journal = Journal {
        operation_id: new_note_id(),
        proposal_id: record.id.clone(),
        artifact_id: record.artifact_id.clone(),
        path: record.path.clone(),
        prior_sha256: String::new(),
        candidate_sha256: fs::sha256_bytes(normalise_for_write(root, &kept.prior).as_bytes()),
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
    };
    let mut decided = record.clone();
    for row in decided.ledger.iter_mut().filter(|row| hunks.iter().any(|h| h.id == row.id)) {
        row.state = journal.settled_state();
        row.decided_at = None;
    }
    ledger::resettle(&mut decided);
    decided.comment_owed = tells;
    let transaction = Transaction {
        dir: &dir,
        artifact_path: &artifact_path,
        record: &record,
        decided: &decided,
        candidate: &kept.prior,
        journal,
        thread_artifact: &thread_artifact,
        discussion,
        stopped: None,
    };
    commit(app, root, store, transaction, tracker)
}

/// PCP-FR-DVWF: remove each kept acceptance that is older than
/// [`KEPT_SECONDS`], or that does not read.
pub(super) fn sweep_old_undo<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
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
    for entry in root.list_dir(dir).unwrap_or_default() {
        let Some(id) = entry.name.strip_suffix(&format!(".{UNDO_EXT}")) else { continue };
        let fresh = read_kept(root, dir, id).is_some_and(|kept| kept.created_at >= oldest);
        if !fresh && root.delete_under(dir, &entry.name, false).is_ok() {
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
    // PCP-FR-RDSM, PCP-FR-SEAY: the main branch write check, before the file is
    // written.
    crate::git::write_guard::commands::require_project_branch_write(
        &app,
        "undo_prompt_change_acceptance",
    )?;
    let root = require_root(&project)?;
    let repo_store = require_store(&project)?;
    // CMS-FR-12 / PCP-FR-16: resolved before anything is written.
    let by = comments::acting_participant(&store, &project)?;
    let taken_back = proposals_dir(&root)
        .ok()
        .and_then(|dir| read_kept(&root, &dir, &proposal_id))
        .map_or(0, |kept| kept.hunks.len());
    let outcome = undo_acceptance(&app, &root, &repo_store, &proposal_id, &by, &tracker, true)
        .inspect_err(|e| log_refusal(&app, "undo_acceptance", e));
    // The file holds the prior text also where the decision comment is still owed.
    let path = match &outcome {
        Ok(done) => Some(done.proposal.path.clone()),
        Err(e) if e == ERR_ACCEPTANCE_INCOMPLETE => {
            read_proposal(&root, &proposal_id).ok().map(|proposal| proposal.path)
        }
        Err(_) => None,
    };
    if let Some(path) = path {
        crate::conversation::edits::record_edits_undone(&app, &path, taken_back, decided_at);
    }
    outcome
}
