//! MPR-FR-QUYY to MPR-FR-SKLA, MPR-FR-HKYH: the decision on one row, the
//! reopen of a rejected row (MPR-FR-MVRX), and the re-prepare request on the
//! demand of the author (MPR-FR-GIJN). A decision changes that row alone
//! (MPR-FR-MQEQ). One decision runs at a time for the open project, in the
//! order the decisions arrive.

use super::applying::{apply_row_kind, Applied};
use super::edits::{check_against_plan, edited_row, IssueNow, RowEdits};
use super::errors::{
    announce, error, log_operation, no_project, ERR_PROPOSAL_NOT_FOUND, ERR_PROPOSAL_OPEN,
    ERR_ROW_DECIDED, ERR_ROW_NOT_FOUND, ERR_ROW_NOT_REJECTED, ERR_ROW_NOT_RETRYABLE,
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
    decide(app, discussion_id, proposal_id, row_key, Decision::Retry, None)
}

/// MPR-FR-GOKE: accept one row of a package, or retry it, as a part of a Go. Where
/// `answered` is true, the agent answers the Go, and the row asks for no follow-up.
pub fn accept_row_in_go<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    (discussion_id, proposal_id, row_key): (&str, &str, &str),
    edits: Option<&RowEdits>,
    retry: bool,
    answered: bool,
) -> Result<MapPlanProposal, MapPlanError> {
    let (decision, edits) = match retry {
        true => (Decision::Retry, None),
        false => (Decision::Accept, edits),
    };
    decide_and_tell(app, (discussion_id, proposal_id, row_key), decision, edits, !answered)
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

/// MPR-FR-SKLA: reject one row. It writes nothing to GitHub, creates no task,
/// and makes no network request.
pub fn reject_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
) -> Result<MapPlanProposal, MapPlanError> {
    decide(app, discussion_id, proposal_id, row_key, Decision::Reject, None)
}

/// MPR-FR-TZNY: reject the named rows that wait, as one act. It answers the
/// proposal and the keys of the rows that it rejected. A refusal changes nothing.
pub fn reject_rows<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_keys: &[String],
) -> Result<(MapPlanProposal, Vec<String>), MapPlanError> {
    let result = open_store(app).and_then(|store| {
        let _turn = lock_decisions();
        let mut proposal = find_proposal(&store, discussion_id, proposal_id)?;
        let rejected = reject_in(&mut proposal.rows, row_keys)?;
        store::write(&store, &proposal)?;
        reprepare::request_automatic(app, &store, &mut proposal);
        follow_up::request_after_decision(app, &store, &mut proposal);
        Ok((proposal, rejected))
    });
    match &result {
        Ok((_, rejected)) => {
            for _ in rejected {
                log_operation(app, false, "reject", "rejected", "", "");
            }
            announce(app, discussion_id);
        }
        Err(e) => log_operation(app, true, "reject", "refused", "", &e.code),
    }
    result.map(|(proposal, rejected)| (rules::with_blocks(proposal), rejected))
}

/// MPR-FR-TZNY: the state of the rows after the act, and the keys that it changed.
fn reject_in(
    rows: &mut [super::model::MapPlanRow],
    keys: &[String],
) -> Result<Vec<String>, MapPlanError> {
    if keys.iter().any(|key| !rows.iter().any(|r| r.key == *key)) {
        return Err(error(ERR_ROW_NOT_FOUND, "The proposal has no such row."));
    }
    let waits = rows.iter_mut().filter(|r| r.state == RowState::Waiting && keys.contains(&r.key));
    let rejected: Vec<String> = waits
        .map(|row| {
            row.state = RowState::Rejected;
            row.key.clone()
        })
        .collect();
    if rejected.is_empty() {
        return Err(error(ERR_ROW_DECIDED, "The rows are decided already."));
    }
    Ok(rejected)
}

fn decide<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
    row_key: &str,
    decision: Decision,
    edits: Option<&RowEdits>,
) -> Result<MapPlanProposal, MapPlanError> {
    decide_and_tell(app, (discussion_id, proposal_id, row_key), decision, edits, true)
}

fn decide_and_tell<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    (discussion_id, proposal_id, row_key): (&str, &str, &str),
    decision: Decision,
    edits: Option<&RowEdits>,
    follows_up: bool,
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
        if follows_up {
            follow_up::request_after_decision(app, &store, &mut proposal);
        }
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
    if decision == Decision::Retry {
        // MPR-FR-SKZQ: only a failed row with a retryable error.
        if !rules::retryable_failure(&proposal.rows[at]) {
            return Err(error(
                ERR_ROW_NOT_RETRYABLE,
                "Only a row that failed for a temporary cause can be retried.",
            ));
        }
        apply_at(app, store, &mut proposal, at, None)?;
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
            match &effective.rows[at].fields {
                // MPR-FR-EDNC: a row with no change left makes no request.
                RowFields::ModifyIssue(fields) if fields.changes.is_empty() => {
                    let result = RowResult {
                        issue_number: Some(fields.number.clone()),
                        applied_changes: Some(Vec::new()),
                        edited_fields: names,
                        ..RowResult::default()
                    };
                    let row = &mut proposal.rows[at];
                    if result.edited_fields.is_some() {
                        row.fields = effective.rows[at].fields.clone();
                    }
                    row.state = RowState::Accepted;
                    row.result = Some(result);
                }
                _ => {
                    let edited = names.map(|names| (&effective, names));
                    apply_at(app, store, &mut proposal, at, edited)?;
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
    // MPR-FR-MNTY: the edits of the author read a GitHub issue. A row of a Flow
    // names an item id, which GitHub does not hold.
    let number = fields.number.as_u64().ok_or_else(|| {
        error(crate::delivery::source::ERR_NOT_GITHUB_SOURCE, "The row names a Flow item.")
    })?;
    let (issue, labels_known) =
        crate::delivery::github::plan_reads::plan_issue_now(app, number, edits.touches_labels())
            .map_err(|e| error(&e.code, &e.message))?;
    Ok(Some(IssueNow { issue, labels_known }))
}

/// MPR-FR-YCHW to MPR-FR-VMXC, MPR-FR-TVOR: apply the row at `at`, and set its
/// state. A failure keeps what the attempts wrote, so a retry resumes from it.
/// A refusal changes nothing.
fn apply_at<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &RootFs,
    proposal: &mut MapPlanProposal,
    at: usize,
    edited: Option<(&MapPlanProposal, Vec<String>)>,
) -> Result<(), MapPlanError> {
    let project = app.open_project_state().ok_or_else(no_project)?;
    // MPR-FR-CKKE: the instant from which a retry looks for an issue that the
    // first attempt of a create made.
    let mut before = proposal.rows[at].progress.clone();
    // A failed row with no instant keeps the fallback of MPR-FR-CKKE (the
    // creation of the proposal): a later instant can miss the issue that the
    // first attempt made.
    // MPR-FR-BUTS: a row of a `file` source records no progress.
    let flow = proposal.source == super::model::PlanSource::File;
    if matches!(proposal.rows[at].fields, RowFields::CreateIssue(_) | RowFields::CreateMilestone(_))
        && !flow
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
    // MPR-FR-KYHC: the attempt that writes the Status is the one that the
    // approval follows. A later attempt does not follow it again.
    let written = status_written(before.as_ref());
    let status =
        status_move(&edited.as_ref().map_or(&*proposal, |(effective, _)| *effective).rows[at])
            .filter(|_| !written);
    // MPR-FR-EDTS: an accept with edits applies the row as it is after the
    // edits.
    let applied = {
        let source: &MapPlanProposal = match &edited {
            Some((effective, _)) => effective,
            None => proposal,
        };
        apply_row_kind(app, &project, store, source, at)
    };
    match applied {
        Applied::Refused(refusal) => return Err(refusal),
        Applied::Done(mut result) => {
            let row = &mut proposal.rows[at];
            // MPR-FR-EDST: the row keeps the applied values and the mark. A row
            // that fails keeps the values of the proposal.
            if let Some((effective, names)) = edited {
                row.fields = effective.rows[at].fields.clone();
                result.edited_fields = Some(names);
            }
            row.state = RowState::Accepted;
            result.approval_error = match written {
                true => before.and_then(|p| p.approval_error),
                false => status.and_then(|s| s.follow(app)),
            };
            let task = result.task_id.clone();
            row.result = Some(*result);
            row.error = None;
            row.progress = None;
            let accepted = &proposal.rows[at];
            if let (RowFields::NewTask(fields), Some(task_id)) = (&accepted.fields, task) {
                // MPR-FR-OUMM: a task of a package belongs to the item that its
                // feature row made.
                let made = fields.parent_row.as_deref().and_then(|key| made_item(proposal, key));
                let named = made.or_else(|| fields.item.as_ref().map(|i| i.id.clone()));
                attach_task(app, named, proposal.owner.as_ref(), &task_id);
            }
            super::task_rows::store_orders(app, proposal, at);
        }
        Applied::Failed(failure, partial) => {
            let row = &mut proposal.rows[at];
            row.state = RowState::Failed;
            row.error = Some(failure);
            row.progress =
                if flow { None } else { super::applying::merged_progress(before, partial) };
            if let (Some(status), true) = (status, status_written(row.progress.as_ref())) {
                let refused = status.follow(app);
                if let Some(progress) = &mut row.progress {
                    progress.approval_error = refused;
                }
            }
        }
    }
    Ok(())
}

/// MPR-FR-KYHC: the change of the Status that a row makes.
struct StatusMove {
    item_id: String,
    before: Option<String>,
    after: String,
}

/// MPR-FR-KYHC: the Status change of a row of a GitHub plan. The value before
/// is that of the proposal: a write is made only where GitHub still holds it
/// (MPR-FR-RTGH).
fn status_move(row: &super::model::MapPlanRow) -> Option<StatusMove> {
    let RowFields::ModifyIssue(fields) = &row.fields else { return None };
    let change = fields.changes.iter().find(|c| c.field == "status")?;
    Some(StatusMove {
        item_id: crate::delivery::github::plan::issue_id(fields.number.as_u64()?),
        before: change.before.as_str().map(str::to_string),
        after: change.after.as_str()?.to_string(),
    })
}

/// Whether the attempts of a row wrote its Status.
fn status_written(progress: Option<&super::model::RowProgress>) -> bool {
    progress.is_some_and(|p| p.fields_done.iter().any(|f| f == "status"))
}

impl StatusMove {
    fn follow<R: tauri::Runtime>(
        self,
        app: &tauri::AppHandle<R>,
    ) -> Option<super::model::RowError> {
        crate::factory::orchestrator::ready::follow_status(
            app,
            &crate::logging::BUFFER,
            &crate::factory::orchestrator::effects::LiveEffects,
            &self.item_id,
            self.before.as_deref(),
            &self.after,
        )
        .map(|e| super::model::RowError {
            code: e.code,
            message: e.message,
            ..Default::default()
        })
    }
}

/// MPR-FR-OUMM: the id of the plan item that the accepted row `key` made.
pub fn made_item(proposal: &MapPlanProposal, key: &str) -> Option<String> {
    let row = proposal.rows.iter().find(|r| r.key == key)?;
    Some(row.result.as_ref()?.issue_number.as_ref()?.item_id())
}

/// MPR-FR-HNNV, MPR-FR-FKSW: the task of an accepted `new_draft` row belongs
/// to the item that the row names, or to the subject of a
/// discussion of the Factory surface `feature` or `change_request`. A refusal
/// keeps the task and the accept, and the Factory logs it.
fn attach_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    named: Option<String>,
    owner: Option<&super::owner::ProposalOwner>,
    task_id: &str,
) {
    use crate::comments::{DiscussionTarget, FactorySurface};
    let subject = || match owner.map(|o| &o.target) {
        Some(DiscussionTarget::Factory {
            surface: FactorySurface::Feature | FactorySurface::FeatureTasks,
            subject,
        }) => subject.clone(),
        _ => None,
    };
    let Some(item_id) = named.or_else(subject) else { return };
    let _ = crate::factory::orchestrator::ops_publish::attach_task(
        app,
        &crate::logging::BUFFER,
        &crate::factory::orchestrator::effects::LiveEffects,
        &item_id,
        task_id,
    );
}
