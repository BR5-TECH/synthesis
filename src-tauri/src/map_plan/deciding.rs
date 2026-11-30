//! MPR-FR-QUYY to MPR-FR-SKLA, MPR-FR-HKYH: the decision on one row, the
//! reopen of a rejected row (MPR-FR-MVRX), and the re-prepare request on the
//! demand of the author (MPR-FR-GIJN). A decision changes that row alone
//! (MPR-FR-MQEQ). One decision runs at a time for the open project, in the
//! order the decisions arrive.

use super::applying::{apply_row_kind, Applied};
use super::edits::{check_against_plan, edited_row, IssueNow, RowEdits};
use super::errors::{
    announce, error, log_operation, no_project, ERR_PROPOSAL_NOT_FOUND, ERR_PROPOSAL_OPEN,
    ERR_ROW_DECIDED, ERR_ROW_NOT_FOUND, ERR_ROW_NOT_REJECTED,
};
use super::model::{MapPlanError, MapPlanProposal, RowFields, RowResult, RowState};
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
}

impl Decision {
    fn name(self) -> &'static str {
        match self {
            Decision::Accept => "accept",
            Decision::Reject => "reject",
        }
    }
}

/// MPR-FR-YCHW to MPR-FR-VMXC: accept one row. The row is applied, and it
/// becomes `accepted` or `failed`. A refusal changes nothing.
pub fn accept_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    accept_row_with_edits(app, discussion_id, proposal_id, row_key, None)
}

/// MPR-FR-EDTS to MPR-FR-EDNC: accept one row with the edits of the author
/// over its fields. The edits are checked before any write (MPR-FR-EDVL). A
/// refusal changes nothing.
pub fn accept_row_with_edits<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
    edits: Option<&RowEdits>,
) -> Result<MapPlanProposal, MapPlanError> {
    decide(app, discussion_id, proposal_id, row_key, Decision::Accept, edits)
}

/// MPR-FR-SKLA: reject one row. It writes nothing to GitHub, creates no draft,
/// and makes no network request.
pub fn reject_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    decide(app, discussion_id, proposal_id, row_key, Decision::Reject, None)
}

fn decide<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
    decision: Decision,
    edits: Option<&RowEdits>,
) -> Result<MapPlanProposal, MapPlanError> {
    let mut kind = "";
    let result = open_store(app).and_then(|store| {
        let _turn = lock_decisions();
        let target = (discussion_id, proposal_id, row_key);
        let mut proposal = decide_in(app, &store, target, (decision, edits), &mut kind)?;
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
            // MPR-FR-KZRN: the names of the edited fields, never their values.
            if let Some(names) =
                row.and_then(|r| r.result.as_ref()).and_then(|r| r.edited_fields.as_ref())
            {
                crate::logging::log_info(
                    app,
                    &crate::logging::BUFFER,
                    &[crate::logging::Domain::Backend],
                    "map plan row accepted with edits",
                    crate::log_fields! { "kind" => kind, "fields" => names.join(",") },
                );
            }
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
    (discussion_id, proposal_id, row_key): (&str, &str, &str),
    (decision, edits): (Decision, Option<&RowEdits>),
    kind: &mut &'static str,
) -> Result<MapPlanProposal, MapPlanError> {
    let mut proposal = find_proposal(store, discussion_id, proposal_id)?;
    let at = proposal
        .rows
        .iter()
        .position(|r| r.key == row_key)
        .ok_or_else(|| error(ERR_ROW_NOT_FOUND, "The proposal has no such row."))?;
    *kind = rules::kind_name(&proposal.rows[at].fields);
    // MPR-FR-QUYY: a decided row never changes state again.
    if proposal.rows[at].state != RowState::Waiting {
        return Err(error(ERR_ROW_DECIDED, "The row is decided already."));
    }
    match decision {
        Decision::Reject => proposal.rows[at].state = RowState::Rejected,
        Decision::Accept => {
            // MPR-FR-EDTS: the edits go over the fields of the row. The rest of
            // the accept reads the row as it would be after the edits.
            let edited = match edits.filter(|e| !e.is_empty()) {
                Some(edits) => {
                    let now = issue_now(app, &proposal.rows[at].fields, edits)?;
                    Some(edited_row(&proposal.rows, at, edits, now.as_ref())?)
                }
                None => None,
            }
            .filter(|e| !e.names.is_empty());
            let mut effective = proposal.clone();
            if let Some(edited) = &edited {
                effective.rows[at].fields = edited.fields.clone();
            }
            // MPR-FR-EDVL: check the names and the parents before the block and
            // before the first write. A row with no change left asks no check.
            let has_change = !matches!(
                &effective.rows[at].fields,
                RowFields::ModifyIssue(fields) if fields.changes.is_empty()
            );
            if let Some(edited) = edited.as_ref().filter(|_| has_change) {
                check_against_plan(app, edited)?;
            }
            // MPR-FR-YLKL: a blocked row is refused, and nothing changes.
            if let Some(block) = rules::block_of(&effective.rows, at) {
                return Err(match block.on {
                    super::model::BlockOn::Parent => {
                        super::errors::parent_not_accepted(block.reason)
                    }
                    super::model::BlockOn::Milestone => {
                        super::errors::milestone_not_accepted(block.reason)
                    }
                });
            }
            let names = edited.as_ref().map(|e| e.names.clone());
            let applied = match &effective.rows[at].fields {
                // MPR-FR-EDNC: a row with no change left makes no request.
                RowFields::ModifyIssue(fields) if fields.changes.is_empty() => {
                    Applied::Done(Box::new(RowResult {
                        issue_number: Some(fields.number),
                        applied_changes: Some(Vec::new()),
                        ..RowResult::default()
                    }))
                }
                _ => {
                    let project = app.open_project_state().ok_or_else(no_project)?;
                    apply_row_kind(app, &project, store, &effective, at)
                }
            };
            match applied {
                Applied::Refused(refusal) => return Err(refusal),
                Applied::Done(mut result) => {
                    let row = &mut proposal.rows[at];
                    // MPR-FR-EDST: the row keeps the applied values and the mark.
                    if let Some(names) = names {
                        row.fields = effective.rows[at].fields.clone();
                        result.edited_fields = Some(names);
                    }
                    row.state = RowState::Accepted;
                    row.result = Some(*result);
                }
                Applied::Failed(failure) => {
                    let row = &mut proposal.rows[at];
                    row.state = RowState::Failed;
                    row.error = Some(failure);
                }
            }
        }
    }
    store::write(store, &proposal)?;
    Ok(proposal)
}

/// MPR-FR-EDST: the issue of a changed row as the plan holds it now. A read of
/// GitHub is made only where the edits change the labels.
fn issue_now<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    fields: &RowFields,
    edits: &RowEdits,
) -> Result<Option<IssueNow>, MapPlanError> {
    let RowFields::ModifyIssue(fields) = fields else {
        return Ok(None);
    };
    let (issue, labels_known) = crate::delivery::github::plan_reads::plan_issue_now(
        app,
        fields.number,
        edits.touches_labels(),
    )
    .map_err(|e| error(&e.code, &e.message))?;
    Ok(Some(IssueNow { issue, labels_known }))
}
