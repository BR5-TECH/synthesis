//! An act of the author on another surface that changes files
//! (`DRF-drift-checks.md` DRF-FR-FGMR, PCP-FR-TFQW). Each file gets one proposal
//! that is accepted at once, so the change has the write path, the undo, and the
//! history of each other accepted change. The author made one decision, so no
//! decision comment tells it a second time.

use super::*;

/// The new texts of one act.
pub(crate) struct AuthorTexts<'a> {
    /// The operation of the author, for the main branch write check.
    pub operation: &'static str,
    /// The comment that names the act, for the agent alone.
    pub body: &'a str,
    pub discussion_id: &'a str,
    /// Each file with its whole new text. Each text differs from its file.
    pub files: &'a [(String, String)],
}

/// The roots and the acting person of the open project.
struct Stores<'a, R: tauri::Runtime> {
    app: &'a tauri::AppHandle<R>,
    root: fs::RootFs,
    repo_store: fs::RootFs,
    by: Participant,
}

impl<'a, R: tauri::Runtime> Stores<'a, R>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    fn open(app: &'a tauri::AppHandle<R>) -> Result<Self, String> {
        use crate::project::OpenProject as _;
        use tauri::Manager as _;
        let no_project = || ERR_NO_PROJECT_OPEN.to_string();
        let settings = app.try_state::<GlobalSettingsStore>().ok_or_else(no_project)?;
        let project = app.open_project_state().ok_or_else(no_project)?;
        let by = comments::acting_participant(&settings, &project)?;
        Ok(Self { app, root: require_root(&project)?, repo_store: require_store(&project)?, by })
    }

    fn accept(&self, proposal: &PromptChangeProposal) -> Result<(), String> {
        use crate::project_scope::ProjectStores as _;
        let tracker = self.app.try_project_store::<ContentTracker>().ok_or(ERR_NO_PROJECT_OPEN)?;
        let hunk_ids: Vec<String> = proposal.ledger.iter().map(|row| row.id.clone()).collect();
        let request = BatchRequest {
            proposal_id: &proposal.id,
            hunk_ids: &hunk_ids,
            feedback: None,
            by: &self.by,
            tells: false,
            // The act was given for the active worktree.
            target: &Target::active(&self.root),
        };
        let done = accept_batch(self.app, &self.root, &self.repo_store, request, &tracker)?;
        match done.stopped {
            None => Ok(()),
            // Each hunk was found in the text a moment ago, so another program
            // writes the file now.
            Some(stop) => {
                self.take_back(&proposal.id);
                Err(stop.error)
            }
        }
    }

    /// Put the file of an accepted proposal back as it was.
    fn take_back(&self, proposal_id: &str) {
        use crate::project_scope::ProjectStores as _;
        let Some(tracker) = self.app.try_project_store::<ContentTracker>() else { return };
        let (root, store) = (&self.root, &self.repo_store);
        let taken = undo_acceptance(self.app, root, store, proposal_id, &self.by, &tracker, false);
        if let Err(reason) = taken {
            log_refusal(self.app, "take_back_author_texts", &reason);
        }
    }

    /// Remove a proposal that is not accepted, so that its file is free.
    fn discard(&self, proposal: &PromptChangeProposal) {
        let _guard = artifact_lock(&proposal.artifact_id);
        let still_open = read_proposal(&self.repo_store, &proposal.id)
            .map(|p| p.state != PromptProposalState::Accepted);
        let Ok(dir) = proposals_dir(&self.repo_store) else { return };
        if still_open.unwrap_or(false) {
            for ext in [HUNKS_EXT, UNDO_EXT, RECORD_EXT] {
                let _ = self.repo_store.delete_under(&dir, format!("{}.{ext}", proposal.id), false);
            }
        }
    }
}

/// PCP-FR-TFQW: write each text as one accepted proposal of its file. All the files
/// are written, or none. Answers the proposals.
pub(crate) fn write_author_texts<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    act: &AuthorTexts<'_>,
) -> Result<Vec<PromptChangeProposal>, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // PCP-FR-RDSM: the main branch write check, before a file is written.
    crate::git::write_guard::commands::require_project_branch_write(app, act.operation)?;
    let stores = Stores::open(app)?;
    let documents: Vec<ProposedDocument<'_>> = act
        .files
        .iter()
        .map(|(path, text)| ProposedDocument {
            artifact_id: path,
            change: ProposedChange::Decided(text),
        })
        .collect();
    let new = NewPromptProposals {
        documents: &documents,
        rationale: act.body,
        agent: &Participant::synthesis(),
        thread_id: act.discussion_id,
    };
    let recorded =
        record_prompt_proposals(app, &stores.root, &stores.repo_store, new).map_err(|refused| {
            log_refusal(app, act.operation, &format!("{:?}", refused.refusal));
            match refused.refusal {
                RecordRefusal::ProposalPending => ERR_PROPOSAL_PENDING.to_string(),
                _ => ERR_WRITE_FAILED.to_string(),
            }
        })?;
    for (at, proposal) in recorded.iter().enumerate() {
        if let Err(reason) = stores.accept(proposal) {
            log_refusal(app, act.operation, &reason);
            recorded[..at].iter().for_each(|done| stores.take_back(&done.id));
            recorded.iter().for_each(|one| stores.discard(one));
            return Err(reason);
        }
    }
    Ok(recorded)
}

/// PCP-FR-TFQW: take the texts of [`write_author_texts`] back, where the rest of the
/// act could not be done.
pub(crate) fn take_author_texts_back<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    written: &[PromptChangeProposal],
) where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let Ok(stores) = Stores::open(app) else { return };
    for proposal in written {
        stores.take_back(&proposal.id);
        stores.discard(proposal);
    }
}
