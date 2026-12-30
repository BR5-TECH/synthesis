//! Reconciling an acceptance that did not finish, and the sweep (PCP-FR-14,
//! PCP-FR-20).

use super::*;

/// What a reconciliation did, for a caller that has to answer from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reconciliation {
    /// No journal stood — the proposal is settled already.
    Nothing,
    /// A transaction that never committed was undone (PCP-FR-14).
    RolledBack,
    /// A committed acceptance was settled; the comment carried where one was
    /// appended by this run or was already there.
    Settled { proposal_id: String, comment_id: Option<String> },
}

/// PCP-FR-14: settle an interrupted transaction, reading the artifact's own
/// bytes against the two checksums the journal recorded.
///
/// Idempotent: running it twice does what running it once did, and a
/// reconciliation interrupted part-way is completed by the next run. A proposal
/// with no journal reconciles in one absent-file read, so the ordinary path
/// costs nothing.
pub fn reconcile<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
) -> Result<Reconciliation, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Ok(record) = read_proposal(store, proposal_id) else {
        return Ok(Reconciliation::Nothing);
    };
    let _guard = artifact_lock(&record.artifact_id);
    reconcile_locked(app, root, store, proposal_id)
}

/// [`reconcile`] for a caller already holding the artifact's lock.
pub(super) fn reconcile_locked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
) -> Result<Reconciliation, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let dir = proposals_dir(store)?;
    let journal_path = at(&dir, proposal_id, JOURNAL_EXT);
    if store.file_info(&journal_path).is_err() {
        return Ok(Reconciliation::Nothing);
    }
    // A journal that will not parse is an error rather than an absence: acting
    // as though no operation stood would let a second acceptance run over an
    // artifact whose first one may have written half of itself.
    let journal =
        store.read_toml::<Journal>(&journal_path).map_err(|_| ERR_WRITE_FAILED.to_string())?;
    let record = read_proposal(store, proposal_id)?;

    // What to do is read from the artifact's own bytes, at the place of the
    // operation (EDN-FR-TMEN). A place that is gone matches neither checksum.
    let target = target_of_landed(app, root, journal.landed_at.as_ref());
    let current = target.as_ref().and_then(|t| t.root()).and_then(|root| {
        let path = fs::resolve_under(root.path(), &journal.artifact_id).ok()?;
        root.sha256_file(path).ok()
    });

    if current.as_deref() == Some(journal.candidate_sha256.as_str()) {
        // The commit point was passed.
        //
        // Read first, and deliberately so, for the one case where the two
        // checksums coincide — a hunk whose acceptance leaves the file as it
        // was. The file then reads the same whichever side of the commit point
        // the operation stopped on, so settling `accepted` is truthful either
        // way: the author activated Accept (a journal exists for no other
        // reason) and the file holds exactly the bytes they accepted.
        // PCP-FR-ZIHB: a batch acceptance settles every hunk it names.
        let hunk_ids: Vec<String> = journal.hunks().into_iter().map(|hunk| hunk.id).collect();
        let mut settled = record.clone();
        let moves = |row: &HunkLedgerRow| hunk_ids.contains(&row.id) && journal.moves(row.state);
        if settled.ledger.iter().any(moves) {
            let now = now_rfc3339();
            for row in settled.ledger.iter_mut().filter(|row| moves(row)) {
                row.state = journal.settled_state();
                row.decided_at = (!journal.undo).then(|| now.clone());
                row.landed_at = journal.landed_at.clone().filter(|_| !journal.undo);
            }
            ledger::resettle(&mut settled);
            settled.comment_owed = journal.resolves;
            store
                .write_toml_atomic(at(&dir, proposal_id, RECORD_EXT), &settled)
                .map_err(|_| ERR_WRITE_FAILED.to_string())?;
        }
        // PCP-FR-IYQE: as after the commit point of the operation itself.
        settle_undo(app, store, &dir, &journal);
        // EDN-FR-ZWZC: a commit that is made already changes nothing.
        if let Some(target) = &target {
            edit_destination::after_write(app, target, &journal.artifact_id, journal.undo);
        }
        let comment_id;
        if settled.comment_owed {
            let (thread_artifact, discussion) = locate_thread(root, store, &journal.thread_id)
                .map_err(|_| ERR_WRITE_FAILED.to_string())?;
            match append_decision(app, store, &journal, &thread_artifact, discussion) {
                Ok(()) => {
                    settled = clear_owed(store, &dir, proposal_id)?;
                    comment_id = Some(journal.comment_id.clone());
                }
                Err(reason) => {
                    // The journal stays exactly where it was, so the next
                    // reconciliation finds the same debt and the same means of
                    // paying it.
                    log_recovery(app, "comment_owed", &record, &reason);
                    announce(app, store, &BUFFER, &settled, PromptProposalChangeCause::Reconciled);
                    return Ok(Reconciliation::Settled {
                        proposal_id: proposal_id.to_string(),
                        comment_id: None,
                    });
                }
            }
        } else {
            comment_id = journal.resolves.then(|| journal.comment_id.clone());
        }
        finish(store, &dir, proposal_id);
        log_recovery(app, "roll_forward", &settled, "commit point passed");
        announce(app, store, &BUFFER, &settled, PromptProposalChangeCause::Reconciled);
        return Ok(Reconciliation::Settled { proposal_id: proposal_id.to_string(), comment_id });
    }

    if current.as_deref() != Some(journal.prior_sha256.as_str()) {
        // PCP-FR-14: something outside this transaction has written that file,
        // so the file is left exactly as it is — nothing this module has is a
        // better answer than the bytes an author or another process put there.
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "prompt change acceptance left an unrecognised file alone",
            log_fields! {
                "artifactId" => &journal.artifact_id,
                "proposalId" => proposal_id,
                "path" => &journal.path,
            },
        );
    }

    // The artifact write never landed — or the file has moved on and the safe
    // settlement is the same. Back to `pending`, so it is offered again rather
    // than claimed as accepted on evidence that no longer exists.
    roll_back(store, &dir, &journal).map_err(|_| ERR_WRITE_FAILED.to_string())?;
    log_recovery(app, "rollback", &record, "interrupted before commit");
    Ok(Reconciliation::RolledBack)
}

/// EDN-FR-TMEN: the place of an operation, or `None` where it is gone. An older
/// operation names none, and its file is in the active worktree.
pub(super) fn target_of_landed<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    landed: Option<&LandedAt>,
) -> Option<Target> {
    match landed {
        None => Some(Target::active(root)),
        Some(landed) => edit_destination::target_of(app, root, &landed.destination).ok(),
    }
}

/// PCP-FR-14: reconcile every journal the folder holds, and PCP-FR-20's sweep.
///
/// Runs at project open and on every worktree change, before any surface has
/// been served an artifact.
pub fn on_content_root_mounted<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // PCP-FR-VVZO: before a journal is read, because an older build left it there.
    moving::move_in(app, root, store);
    let Ok(dir) = proposals_dir(store) else {
        return;
    };
    let Ok(entries) = store.list_dir(&dir) else {
        return;
    };
    for entry in entries {
        let Some(id) = entry.name.strip_suffix(&format!(".{JOURNAL_EXT}")) else {
            continue;
        };
        if !is_valid_proposal_id(id) {
            continue;
        }
        let _ = reconcile(app, root, store, id);
    }
    sweep_on_content_root_mounted(app, root, store);
}

/// PCP-FR-20's sweep alone: the record and hunks of a **decided** proposal
/// whose artifact the project no longer holds.
///
/// The project holds a file while one of its worktrees holds it.
fn sweep_on_content_root_mounted<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Ok(dir) = proposals_dir(store) else {
        return;
    };
    sweep_old_undo(app, store, &dir);
    let worktrees = edit_destination::worktree_roots(root);
    let is_held = |id: &str| worktrees.iter().any(|w| w.file_info(w.path().join(id)).is_ok());
    // A pending proposal is never swept, whatever its target has become,
    // because it is still the author's to decline.
    for record in read_all(store) {
        if record.state == PromptProposalState::Pending {
            continue;
        }
        // EDN-FR-HICV: the branch of a task has the file in a worktree that Git hides.
        let is_landed = |landed: &LandedAt| match &landed.destination {
            EditDestination::TaskStart { .. } => true,
            place => edit_destination::root_of(app, root, place)
                .is_some_and(|w| w.file_info(w.path().join(&record.artifact_id)).is_ok()),
        };
        let has_landed = record.ledger.iter().filter_map(|row| row.landed_at.as_ref());
        if !is_held(&record.artifact_id) && !has_landed.into_iter().any(is_landed) {
            let _ = store.delete_under(&dir, format!("{}.{RECORD_EXT}", record.id), false);
            let _ = store.delete_under(&dir, format!("{}.{CONTENT_EXT}", record.id), false);
            let _ = store.delete_under(&dir, format!("{}.{HUNKS_EXT}", record.id), false);
            let _ = store.delete_under(&dir, format!("{}.{UNDO_EXT}", record.id), false);
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend],
                "prompt change proposal swept",
                log_fields! {
                    "artifactId" => &record.artifact_id,
                    "proposalId" => &record.id,
                    "path" => &record.path,
                },
            );
        }
    }
}
