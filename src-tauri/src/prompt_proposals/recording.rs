//! Recording a prompt change proposal — the **only** path by which one comes
//! into existence (`PCP-prompt-change-proposals.md` PCP-FR-05, PCP-FR-CNVT).

use super::*;

/// What a caller hands [`record_prompt_proposal`]. A struct rather than five
/// positional arguments, three of which are strings that would transpose
/// silently.
pub struct NewPromptProposal<'a> {
    pub artifact_id: &'a str,
    /// The complete new text, or the hunks (PCP-FR-CNVT).
    pub change: ProposedChange<'a>,
    pub rationale: &'a str,
    pub agent: &'a Participant,
    /// The conversation the turn belongs to (PCP-FR-05's `origin`).
    pub thread_id: &'a str,
}

/// One file of a recording, with what the caller proposes for it.
pub struct ProposedDocument<'a> {
    pub artifact_id: &'a str,
    /// The complete new text, or the hunks (PCP-FR-CNVT).
    pub change: ProposedChange<'a>,
}

/// What a caller hands [`record_prompt_proposals`]: one or more files, and the
/// one comment that carries the proposal of each.
pub struct NewPromptProposals<'a> {
    pub documents: &'a [ProposedDocument<'a>],
    pub rationale: &'a str,
    pub agent: &'a Participant,
    pub thread_id: &'a str,
}

/// PPC-FR-TOFM: why a recording of several files wrote nothing, and the place
/// of the file that it is about in the list. `None` where it is about no one
/// file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentRefusal {
    pub index: Option<usize>,
    pub refusal: RecordRefusal,
}

impl From<RecordRefusal> for DocumentRefusal {
    fn from(refusal: RecordRefusal) -> Self {
        DocumentRefusal { index: None, refusal }
    }
}

/// PCP-FR-05: a proposal for one file, with its comment.
///
/// Internal by construction — no Tauri command creates one, so no frontend call
/// can record a proposal, forge one against an artifact, or attribute one to an
/// agent, exactly as none can attribute a comment to one (CMS-FR-41).
pub fn record_prompt_proposal<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    store: &fs::RootFs,
    new: NewPromptProposal<'_>,
) -> Result<PromptChangeProposal, RecordRefusal>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let NewPromptProposal { artifact_id, change, rationale, agent, thread_id } = new;
    let documents = [ProposedDocument { artifact_id, change }];
    let all = NewPromptProposals { documents: &documents, rationale, agent, thread_id };
    let recorded = record_prompt_proposals(app, root, store, all).map_err(|r| r.refusal)?;
    recorded.into_iter().next().ok_or(RecordRefusal::NotRecorded)
}

/// PCP-FR-05: the **only** path by which a proposal comes into existence: one
/// for each file of the call, and one comment that carries all of them in the
/// given order (PPC-FR-DKUP).
///
/// PCP-FR-06, PPC-FR-TOFM: every file is checked before anything is written, and
/// the writes and the append succeed together or leave nothing behind. The hunks
/// and the records reach disk before the comment is appended, so no folded
/// comment ever names a proposal that is not there; and a failure removes every
/// file that the call wrote before returning.
pub fn record_prompt_proposals<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    // CMS-FR-01, PCP-FR-01: the proposal and the comment that announces it live in
    // the repository machine store.
    store: &fs::RootFs,
    new: NewPromptProposals<'_>,
) -> Result<Vec<PromptChangeProposal>, DocumentRefusal>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // PCP-FR-04: the one-pending check below is a read followed by a write, and
    // AGC-FR-03 puts several turns in flight at once. The locks are taken in
    // one order, so two calls that name the same files never wait for each
    // other. A file that is named twice would wait for itself.
    let mut ids: Vec<&str> = new.documents.iter().map(|d| d.artifact_id).collect();
    ids.sort_unstable();
    if ids.is_empty() || ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(RecordRefusal::NotRecorded.into());
    }
    let _guards: Vec<_> = ids.into_iter().map(artifact_lock).collect();

    let mut planned = Vec::with_capacity(new.documents.len());
    for (index, document) in new.documents.iter().enumerate() {
        let plan = plan_document(root, store, document)
            .map_err(|refusal| DocumentRefusal { index: Some(index), refusal })?;
        planned.push(plan);
    }

    let (thread_artifact, discussion) =
        locate_thread(root, store, new.thread_id).map_err(|_| RecordRefusal::NotRecorded)?;
    let target = thread_ref(&thread_artifact, discussion);
    // CMS-FR-17: a resolved conversation takes no comment.
    if comments::thread_at(store, target, new.thread_id)
        .map_err(|_| RecordRefusal::NotRecorded)?
        .resolved
    {
        return Err(RecordRefusal::ThreadResolved.into());
    }

    let dir = ensure_folder(store).map_err(|_| RecordRefusal::NotRecorded)?;
    let now = now_rfc3339();
    // PCP-FR-06: the comment id is minted **here**, before any write, so each
    // record can name the comment it will be announced by.
    let comment_id = new_note_id();
    let records: Vec<PromptChangeProposal> = new
        .documents
        .iter()
        .zip(&planned)
        .map(|(document, plan)| new_record(document.artifact_id, plan, &new, &comment_id, &now))
        .collect();

    let cleanup = || {
        for record in &records {
            let _ = store.delete_under(&dir, format!("{}.{HUNKS_EXT}", record.id), false);
            let _ = store.delete_under(&dir, format!("{}.{RECORD_EXT}", record.id), false);
        }
    };
    for (record, plan) in records.iter().zip(&planned) {
        // PCP-FR-CNVT: the hunk bodies beside the record rather than in it,
        // because listing reads records and never a document (PCP-FR-10).
        let written = store
            .write_text_atomic(at(&dir, &record.id, HUNKS_EXT), &plan.document.to_toml())
            .and_then(|()| store.write_toml_atomic(at(&dir, &record.id, RECORD_EXT), record));
        if written.is_err() {
            cleanup();
            return Err(RecordRefusal::NotRecorded.into());
        }
    }

    let attachments = records
        .iter()
        .map(|record| Attachment::PromptProposal {
            proposal_id: record.id.clone(),
            artifact_id: record.artifact_id.clone(),
            path: record.path.clone(),
            update: None,
        })
        .collect();
    let appended = match comments::append_agent_comment_with(
        store,
        target,
        new.thread_id,
        comment_id,
        new.rationale.to_string(),
        attachments,
        comments::Stamp { by: new.agent, at: &now },
    ) {
        Ok(thread) => thread,
        Err(error) => {
            // PCP-FR-06: a failure to append removes **every** file, so the one
            // pending slot of each artifact is free again.
            cleanup();
            return Err(if error == comments::ERR_DISCUSSION_RESOLVED {
                RecordRefusal::ThreadResolved.into()
            } else {
                RecordRefusal::NotRecorded.into()
            });
        }
    };

    // CMS-FR-51 / PCP-FR-06: the conversation announces itself the moment the
    // offer is in it.
    comments::emit_discussion_changed(app, &appended);
    // PCP-FR-17: emitted when a proposal is **recorded**, not only when one is
    // decided.
    for record in &records {
        announce(app, store, &BUFFER, record, PromptProposalChangeCause::Recorded);
    }
    Ok(records)
}

/// One file of a recording after its checks: the hunks, and the file as the
/// agent read it.
struct PlannedDocument {
    document: crate::text_hunks::hunks::HunkDocument,
    base_sha256: String,
}

/// PCP-FR-07: the checks of one file, in the order a caller can act on. Writes
/// nothing. The caller holds the lock of the file.
fn plan_document(
    root: &fs::RootFs,
    store: &fs::RootFs,
    new: &ProposedDocument<'_>,
) -> Result<PlannedDocument, RecordRefusal> {
    // PCP-FR-BPII: an Architecture file takes diagram hunks alone, and a
    // `content` change is converted into text hunks.
    let diagrams_only = match new.change {
        ProposedChange::Content(_) | ProposedChange::Decided(_) => false,
        ProposedChange::Hunks(hunks) => hunks.iter().all(|hunk| hunk.diagram),
    };
    let artifact_path =
        require_proposable_artifact(root, new.artifact_id, diagrams_only).map_err(|e| {
            match e.as_str() {
                ERR_NOT_A_PROMPT_ARTIFACT => RecordRefusal::NotAPromptArtifact,
                _ => RecordRefusal::ArtifactNotFound,
            }
        })?;
    if pending_for(store, new.artifact_id).is_some() {
        return Err(RecordRefusal::ProposalPending);
    }
    let current = root.read_text(&artifact_path).map_err(|_| RecordRefusal::ArtifactNotFound)?;
    // PCP-FR-CNVT: both forms become hunks here, before any write.
    let mut document = plan_change(&current, new.change)?;
    // PPC-FR-WJHB: text and diagram hunks come in two lists. The author reads
    // them as one list, in the order of the file.
    if document.hunks.iter().any(|h| h.diagram) && document.hunks.iter().any(|h| !h.diagram) {
        document.hunks.sort_by_key(|hunk| hunk.anchor.hint_start);
    }
    // PCP-FR-07: a proposal that changes nothing is nothing to decide. The
    // comparison is against what the write path would actually put on disk
    // (PST-FR-22), so a change of line endings alone changes no byte.
    if current == composed(root, &current, &document)? {
        return Err(RecordRefusal::NoChange);
    }
    Ok(PlannedDocument { document, base_sha256: fs::sha256_bytes(current.as_bytes()) })
}

/// The record of one new proposal, all its hunks `pending`.
fn new_record(
    artifact_id: &str,
    plan: &PlannedDocument,
    new: &NewPromptProposals<'_>,
    comment_id: &str,
    now: &str,
) -> PromptChangeProposal {
    let hunks = &plan.document.hunks;
    let mut record = PromptChangeProposal {
        id: new_note_id(),
        artifact_id: artifact_id.to_string(),
        path: artifact_id.to_string(),
        rationale: new.rationale.to_string(),
        thread_id: new.thread_id.to_string(),
        comment_id: comment_id.to_string(),
        state: PromptProposalState::Pending,
        origin_checksum: None,
        candidate_edited: false,
        comment_owed: false,
        legacy: false,
        base_sha256: Some(plan.base_sha256.clone()),
        hunk_count: 0,
        created_at: now.to_string(),
        decided_at: None,
        undoable: None,
        elsewhere: None,
        counts: HunkCounts::default(),
        ledger: hunks.iter().map(HunkLedgerRow::new).collect(),
        origin_checksums: hunks
            .iter()
            .map(|h| (h.id.clone(), fs::sha256_bytes(h.after_text().as_bytes())))
            .collect(),
        destination: None,
        agent: new.agent.clone(),
    };
    ledger::resettle(&mut record);
    record
}
