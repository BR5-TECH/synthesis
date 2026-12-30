//! The decision functions behind the hunk commands, called in-process by
//! `crate::tools::decide_prompt_changes` (`PCP-prompt-change-proposals.md`
//! PCP-FR-MXSB).
//!
//! Each one calls the same function the matching command calls, with the same
//! arguments, so a decision by tool passes the same checks and transaction
//! (PCP-FR-14), emits the same event, and appends the same decision comment
//! (PCP-FR-VCBX).

use super::*;

/// One hunk decision by `decide_prompt_changes`: the hunk, the author it is
/// recorded as, and the instruction line of PCP-FR-QKCT.
pub(crate) struct HunkByTool<'a> {
    pub(crate) proposal_id: &'a str,
    pub(crate) hunk_id: &'a str,
    pub(crate) by: &'a Participant,
    pub(crate) instruction_line: Option<&'a str>,
}

/// PCP-FR-12 / PCP-FR-MXSB: accept one hunk, with no feedback and with the
/// instruction line of PCP-FR-QKCT.
pub(crate) fn accept_hunk_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    repo_store: &fs::RootFs,
    by_tool: HunkByTool<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    // DPC-FR-DVFA: the destination that the author sees on the card.
    let target = target_for(app, root, repo_store, by_tool.proposal_id, None, "accept_hunk")?;
    let request = DecisionRequest {
        target: Some(&target),
        proposal_id: by_tool.proposal_id,
        decision: Decision::Accept,
        hunk: Some(by_tool.hunk_id),
        // PCP-FR-QKCT: no feedback. The instruction line of a decision by tool
        // takes the place feedback takes, so the decision comment, and the
        // body the journal holds for it, end with that line.
        feedback: by_tool.instruction_line,
        by: by_tool.by,
    };
    decide_in_process(app, "accept_hunk", root, repo_store, request, tracker)
}

/// DIB-FR-EEKX: the hunks of a proposal that wait, with their revisions. An
/// agent that adds or changes a hunk gives another text.
pub(crate) fn pending_basis(proposal: &PromptChangeProposal) -> String {
    let waiting = proposal.ledger.iter().filter(|row| row.state == HunkState::Pending);
    waiting.map(|row| format!("{}:{}", row.id, row.revision)).collect::<Vec<_>>().join(",")
}

/// PCP-FR-ZIHB / DIB-FR-EEKX: accept each hunk of a proposal that waits, as the
/// author, in one batch. A hunk that the author holds for a discussion stays.
pub(crate) fn accept_pending_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal_id: &str,
    place: crate::conversation::Place,
) -> Result<(), String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    use crate::project::OpenProject as _;
    use crate::project_scope::ProjectStores as _;
    use tauri::Manager as _;
    let no_project = || ERR_NO_PROJECT_OPEN.to_string();
    let settings = app.try_state::<GlobalSettingsStore>().ok_or_else(no_project)?;
    let project = app.open_project_state().ok_or_else(no_project)?;
    let tracker = app.try_project_store::<ContentTracker>().ok_or_else(no_project)?;
    let (root, repo_store) = (require_root(&project)?, require_store(&project)?);
    let by = comments::acting_participant(&settings, &project)?;
    let hunk_ids: Vec<String> = read_proposal(&repo_store, proposal_id)?
        .ledger
        .into_iter()
        .filter(|row| row.state == HunkState::Pending)
        .map(|row| row.id)
        .collect();
    // DIB-FR-DPSC.
    let target = target_for(app, &root, &repo_store, proposal_id, None, "accept_hunks")?;
    let request = BatchRequest {
        proposal_id,
        hunk_ids: &hunk_ids,
        feedback: None,
        by: &by,
        tells: true,
        target: &target,
    };
    let outcome = accept_batch(app, &root, &repo_store, request, &tracker)
        .inspect_err(|e| log_refusal(app, "accept_hunks", e))?;
    // CTL-FR-XMCN: the author accepts them in the inbox.
    let stopped = outcome.stopped.as_ref().map(|s| s.hunk_id.as_str());
    let count = crate::conversation::edits::accepted_in_batch(&hunk_ids, stopped);
    record_decided(app, &outcome, (true, Some(count)), place);
    // PCP-FR-XTSA: a batch that stopped is not the whole answer.
    outcome.stopped.map_or(Ok(()), |stop| Err(stop.error))
}

/// PCP-FR-RJHN / DIB-FR-TIMG: decline a proposal as the author, from the inbox.
/// The reason of the author is the feedback of the decision comment.
pub(crate) fn decline_pending_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal_id: &str,
    place: crate::conversation::Place,
) -> Result<(), String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    use crate::project::OpenProject as _;
    use crate::project_scope::ProjectStores as _;
    use tauri::Manager as _;
    let no_project = || ERR_NO_PROJECT_OPEN.to_string();
    let settings = app.try_state::<GlobalSettingsStore>().ok_or_else(no_project)?;
    let project = app.open_project_state().ok_or_else(no_project)?;
    let tracker = app.try_project_store::<ContentTracker>().ok_or_else(no_project)?;
    let (root, repo_store) = (require_root(&project)?, require_store(&project)?);
    let by = comments::acting_participant(&settings, &project)?;
    let request = DecisionRequest {
        target: None,
        proposal_id,
        decision: Decision::Decline,
        hunk: None,
        feedback: place.reason.as_deref(),
        by: &by,
    };
    let outcome = decide_in_process(app, "decline", &root, &repo_store, request, &tracker)?;
    record_decided(app, &outcome, (false, None), place);
    Ok(())
}

/// PCP-FR-RJHN / PCP-FR-MXSB: reject one hunk, with no feedback.
pub(crate) fn reject_hunk_in_process<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    root: &fs::RootFs,
    repo_store: &fs::RootFs,
    by_tool: HunkByTool<'_>,
    tracker: &ContentTracker,
) -> Result<PromptDecisionOutcome, String>
where
    tauri::AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let request = DecisionRequest {
        target: None,
        proposal_id: by_tool.proposal_id,
        decision: Decision::Decline,
        hunk: Some(by_tool.hunk_id),
        // PCP-FR-QKCT: no feedback. The instruction line of a decision by tool
        // takes the place feedback takes, so the decision comment, and the
        // body the journal holds for it, end with that line.
        feedback: by_tool.instruction_line,
        by: by_tool.by,
    };
    decide_in_process(app, "reject_hunk", root, repo_store, request, tracker)
}

/// PCP-FR-LDHK (as DCP-FR-BMLX): whether one hunk resolves nowhere in the
/// file as it stands. A hunk that the document does not hold reads as not
/// lost, so the caller refuses it for the reason that applies to it.
pub(crate) fn hunk_is_lost(
    root: &fs::RootFs,
    store: &fs::RootFs,
    proposal_id: &str,
    hunk_id: &str,
) -> bool {
    let Ok(read) = load_hunks_impl(root, store, proposal_id) else {
        return false;
    };
    read.hunks
        .iter()
        .position(|hunk| hunk.id == hunk_id)
        .and_then(|at| read.resolutions.get(at))
        .is_some_and(|placement| matches!(placement, HunkPlacement::Lost))
}
