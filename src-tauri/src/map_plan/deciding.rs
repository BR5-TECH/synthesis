//! MPR-FR-QUYY to MPR-FR-SKLA, MPR-FR-HKYH: the decision on one row, the
//! reopen of a rejected row (MPR-FR-MVRX), and the re-prepare request on the
//! demand of the author (MPR-FR-GIJN). A decision changes that row alone
//! (MPR-FR-MQEQ). One decision runs at a time for the open project, in the
//! order the decisions arrive.

use super::applying::{apply_row_kind, Applied};
use super::errors::{
    announce, error, log_operation, no_project, ERR_PROPOSAL_NOT_FOUND, ERR_PROPOSAL_OPEN,
    ERR_ROW_DECIDED, ERR_ROW_NOT_FOUND, ERR_ROW_NOT_REJECTED, ERR_ROW_NOT_RETRYABLE,
};
use super::model::{MapPlanError, MapPlanProposal, RowFields, RowState};
use super::recording::open_store;
use super::{follow_up, reprepare, rules, store};
use crate::fs::RootFs;
use crate::project::OpenProject;

/// MPR-FR-HKYH: one decision at a time. The lock is held across the write to
/// GitHub, so a second decision on the same row waits, and then finds it decided.
static DECISIONS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// MPR-FR-HKYH: take the turn of a decision. The lock guards no state in memory,
/// because the files are the state, so a lock that a panic poisoned is safe to
/// take again.
pub(super) fn lock_decisions() -> std::sync::MutexGuard<'static, ()> {
    DECISIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The decision that the author makes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Decision {
    Accept,
    Reject,
    /// MPR-FR-SKZQ: apply a failed row again.
    Retry,
}

impl Decision {
    fn name(self) -> &'static str {
        match self {
            Decision::Accept => "accept",
            Decision::Reject => "reject",
            Decision::Retry => "retry",
        }
    }
}

/// MPR-FR-SKZQ: apply a `failed` row with a retryable error again, with no
/// agent turn. It resumes from the progress of the row, so it makes no second
/// issue (MPR-FR-CKKE). The row becomes `accepted`, or stays `failed`.
pub fn retry_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    decide(app, discussion_id, proposal_id, row_key, Decision::Retry)
}

/// MPR-FR-YCHW to MPR-FR-VMXC: accept one row. The row is applied, and it
/// becomes `accepted` or `failed`. A refusal changes nothing.
pub fn accept_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    decide(app, discussion_id, proposal_id, row_key, Decision::Accept)
}

/// MPR-FR-SKLA: reject one row. It writes nothing to GitHub, creates no draft,
/// and makes no network request.
pub fn reject_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    decide(app, discussion_id, proposal_id, row_key, Decision::Reject)
}

fn decide<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
    decision: Decision,
) -> Result<MapPlanProposal, MapPlanError> {
    let mut kind = "";
    let result = open_store(app).and_then(|store| {
        let _turn = lock_decisions();
        let mut proposal =
            decide_in(app, &store, discussion_id, proposal_id, row_key, decision, &mut kind)?;
        // MPR-FR-LJRO: the decision is made. A request that fails is logged and
        // leaves the decision as it is.
        reprepare::request_automatic(app, &store, &mut proposal);
        // MPR-FR-IANE: the follow-up turn, after the re-prepare had its say.
        follow_up::request_after_decision(app, &store, &mut proposal);
        Ok(proposal)
    });
    match &result {
        Ok(proposal) => {
            let row = proposal.rows.iter().find(|r| r.key == row_key);
            let outcome = match row.map(|r| r.state) {
                Some(RowState::Accepted) => "accepted",
                Some(RowState::Rejected) => "rejected",
                Some(RowState::Failed) => "failed",
                _ => "waiting",
            };
            let code = row.and_then(|r| r.error.as_ref()).map(|e| e.code.as_str()).unwrap_or("");
            log_operation(app, false, decision.name(), outcome, kind, code);
            announce(app, discussion_id);
        }
        Err(e) => log_operation(app, true, decision.name(), "refused", kind, &e.code),
    }
    result.map(rules::with_blocks)
}

/// The proposal of the discussion, or `proposal_not_found`.
fn find_proposal(
    store: &RootFs,
    discussion_id: &str,
    proposal_id: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    store::find(store, proposal_id)
        .filter(|p| p.discussion_id == discussion_id)
        .ok_or_else(|| error(ERR_PROPOSAL_NOT_FOUND, "The proposal does not exist."))
}

/// MPR-FR-MVRX: move a `rejected` row back to `waiting`. It writes nothing to
/// GitHub and needs no network. A refusal changes nothing.
pub fn reopen_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    let mut kind = "";
    let result = open_store(app).and_then(|store| {
        let _turn = lock_decisions();
        reopen_in(&store, discussion_id, proposal_id, row_key, &mut kind)
    });
    match &result {
        Ok(_) => {
            log_operation(app, false, "reopen", "waiting", kind, "");
            announce(app, discussion_id);
        }
        Err(e) => log_operation(app, true, "reopen", "refused", kind, &e.code),
    }
    result.map(rules::with_blocks)
}

fn reopen_in(
    store: &RootFs,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
    kind: &mut &'static str,
) -> Result<MapPlanProposal, MapPlanError> {
    let mut proposal = find_proposal(store, discussion_id, proposal_id)?;
    let at = proposal
        .rows
        .iter()
        .position(|r| r.key == row_key)
        .ok_or_else(|| error(ERR_ROW_NOT_FOUND, "The proposal has no such row."))?;
    *kind = rules::kind_name(&proposal.rows[at].fields);
    if proposal.rows[at].state != RowState::Rejected {
        return Err(error(ERR_ROW_NOT_REJECTED, "Only a rejected row can be reopened."));
    }
    // MPR-FR-SBYA: another proposal of the discussion has an open row.
    let others: Vec<MapPlanProposal> =
        store::read_for(store, discussion_id).into_iter().filter(|p| p.id != proposal.id).collect();
    if rules::has_open_row(&others) {
        return Err(error(
            ERR_PROPOSAL_OPEN,
            "Another proposal of the discussion has a row that waits for a decision.",
        ));
    }
    let row = &mut proposal.rows[at];
    row.state = RowState::Waiting;
    row.error = None;
    row.result = None;
    store::write(store, &proposal)?;
    Ok(proposal)
}

/// MPR-FR-GIJN: request a re-prepare on the demand of the author. A refusal
/// changes nothing.
pub fn request_reprepare<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    let result = open_store(app).and_then(|store| {
        let _turn = lock_decisions();
        let mut proposal = find_proposal(&store, discussion_id, proposal_id)?;
        let discussion = store::read_for(&store, discussion_id);
        if let Some(refusal) = reprepare::manual_refusal(&proposal, &discussion) {
            return Err(refusal);
        }
        reprepare::request(app, &store, &mut proposal)?;
        Ok(proposal)
    });
    match &result {
        Ok(_) => {
            log_operation(app, false, "reprepare", "requested", "manual", "");
            announce(app, discussion_id);
        }
        Err(e) => log_operation(app, true, "reprepare", "refused", "manual", &e.code),
    }
    result.map(rules::with_blocks)
}

fn decide_in<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &RootFs,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
    decision: Decision,
    kind: &mut &'static str,
) -> Result<MapPlanProposal, MapPlanError> {
    let mut proposal = find_proposal(store, discussion_id, proposal_id)?;
    let at = proposal
        .rows
        .iter()
        .position(|r| r.key == row_key)
        .ok_or_else(|| error(ERR_ROW_NOT_FOUND, "The proposal has no such row."))?;
    *kind = rules::kind_name(&proposal.rows[at].fields);
    if decision == Decision::Retry {
        // MPR-FR-SKZQ: only a failed row with a retryable error.
        if !rules::retryable_failure(&proposal.rows[at]) {
            return Err(error(
                ERR_ROW_NOT_RETRYABLE,
                "Only a row that failed for a temporary cause can be retried.",
            ));
        }
        apply_at(app, store, &mut proposal, at)?;
        store::write(store, &proposal)?;
        return Ok(proposal);
    }
    // MPR-FR-QUYY: a decided row never changes state again.
    if proposal.rows[at].state != RowState::Waiting {
        return Err(error(ERR_ROW_DECIDED, "The row is decided already."));
    }
    match decision {
        Decision::Reject => proposal.rows[at].state = RowState::Rejected,
        Decision::Accept | Decision::Retry => {
            // MPR-FR-YLKL: a blocked row is refused, and nothing changes.
            if let Some(block) = rules::block_of(&proposal.rows, at) {
                return Err(super::errors::parent_not_accepted(block.reason));
            }
            apply_at(app, store, &mut proposal, at)?;
        }
    }
    store::write(store, &proposal)?;
    Ok(proposal)
}

/// MPR-FR-YCHW to MPR-FR-VMXC, MPR-FR-TVOR: apply the row at `at`, and set its
/// state. A failure keeps what the attempts wrote, so a retry resumes from it.
/// A refusal changes nothing.
fn apply_at<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &RootFs,
    proposal: &mut MapPlanProposal,
    at: usize,
) -> Result<(), MapPlanError> {
    let project = app.open_project_state().ok_or_else(no_project)?;
    // MPR-FR-CKKE: the instant from which a retry looks for an issue that the
    // first attempt of a create made.
    let mut before = proposal.rows[at].progress.clone();
    // A failed row with no instant keeps the fallback of MPR-FR-CKKE (the
    // creation of the proposal): a later instant can miss the issue that the
    // first attempt made.
    if matches!(proposal.rows[at].fields, RowFields::CreateIssue(_))
        && proposal.rows[at].state == RowState::Waiting
        && before.as_ref().and_then(|p| p.first_attempt_at.as_ref()).is_none()
    {
        let margin = crate::delivery::github::http::retry::CLOCK_MARGIN_SECS;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut progress = before.unwrap_or_default();
        progress.first_attempt_at = Some(crate::notes::format_rfc3339_utc(now - margin));
        before = Some(progress);
    }
    match apply_row_kind(app, &project, store, proposal, at) {
        Applied::Refused(refusal) => return Err(refusal),
        Applied::Done(result) => {
            let row = &mut proposal.rows[at];
            row.state = RowState::Accepted;
            row.result = Some(result);
            row.error = None;
            row.progress = None;
        }
        Applied::Failed(failure, partial) => {
            let row = &mut proposal.rows[at];
            row.state = RowState::Failed;
            row.error = Some(failure);
            row.progress = super::applying::merged_progress(before, partial);
        }
    }
    Ok(())
}
