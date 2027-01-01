//! MPR-FR-YCHW to MPR-FR-XPXP, MPR-FR-VMXC: the write of one accepted row.

use crate::delivery::github::delivery_target;
use crate::delivery::github::edits::{
    apply_row, CloseReason, CreateResume, IssueChangeRow, MilestoneChangeRow, MilestoneResume,
    MilestoneState, NewIssueRow, NewMilestoneRow, PartialWrite, RowWrite,
};
use crate::fs::RootFs;
use crate::github_polling::records::is_configuration_error;
use crate::project::ProjectState;

use super::errors::{error, ERR_ROW_INVALID, ERR_ROW_NOT_FOUND, ERR_TASK_CREATE_FAILED};
use super::model::{
    CreateIssueFields, CreateMilestoneFields, MapPlanError, MapPlanProposal, ModifyIssueFields,
    ModifyMilestoneFields, NewTaskFields, ParentRef, PlanNumber, PlanSource, RowError, RowFields,
    RowProgress, RowResult,
};
use crate::flow_validation::model::Priority;

/// What the write of a row came to.
pub(super) enum Applied {
    /// The row is `accepted` with this result.
    Done(Box<RowResult>),
    /// The row is `failed` with this error, and with what the attempt wrote
    /// (MPR-FR-TVOR). Only a retry moves it (MPR-FR-SKZQ).
    Failed(RowError, Option<Box<PartialWrite>>),
    /// The decision is refused, and the row stays `waiting` (MPR-FR-VMXC).
    Refused(MapPlanError),
}

pub(super) fn row_invalid() -> Applied {
    failed(ERR_ROW_INVALID, "The row names an item that is not a GitHub number.")
}

pub(super) fn failed(code: &str, message: &str) -> Applied {
    Applied::Failed(
        RowError { code: code.to_string(), message: message.to_string(), ..RowError::default() },
        None,
    )
}

/// Apply the row at `at`. MPR-FR-DKTV: a row that wrote a link records the
/// text of each linked part as the one that the author confirmed.
pub(super) fn apply_row_kind<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    store: &RootFs,
    proposal: &MapPlanProposal,
    at: usize,
) -> Applied {
    let applied = write_row(app, project, store, proposal, at);
    if let Applied::Done(result) = &applied {
        if let Some((item_id, entries)) = written_link(proposal, at, result) {
            crate::factory::hld::ops::confirm_links(
                app,
                &crate::logging::BUFFER,
                &item_id,
                &entries,
            );
        }
    }
    applied
}

/// The plan item and the link entries that the accepted row wrote.
fn written_link(
    proposal: &MapPlanProposal,
    at: usize,
    result: &RowResult,
) -> Option<(String, Vec<String>)> {
    let entries = match &proposal.rows[at].fields {
        RowFields::CreateIssue(fields) => fields.hld.clone()?,
        RowFields::ModifyIssue(fields) => {
            let after = &fields.changes.iter().find(|c| c.field == "hld")?.after;
            after.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
        }
        _ => return None,
    };
    let number = serde_json::to_value(result.issue_number.as_ref()?).ok()?;
    let item_id = match number.as_str() {
        Some(id) => id.to_string(),
        None => format!("issue-{}", number.as_u64()?),
    };
    (!entries.is_empty()).then_some((item_id, entries))
}

/// Write the row. A task row makes no request to GitHub.
fn write_row<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    store: &RootFs,
    proposal: &MapPlanProposal,
    at: usize,
) -> Applied {
    match &proposal.rows[at].fields {
        RowFields::NewTask(fields) => return create_task(app, project, store, fields),
        RowFields::ModifyTask(fields) => {
            return super::task_rows::modify_draft(app, project, store, proposal, fields);
        }
        RowFields::DropTask(fields) => {
            return super::task_rows::drop_draft(app, project, fields);
        }
        _ => {}
    }
    // MPR-FR-VMXC: the source that the proposal recorded is the source now.
    match super::flow_apply::source_now(project) {
        Err(refusal) => return Applied::Refused(refusal),
        Ok(now) if now.kind() != proposal.source => {
            return Applied::Refused(error(
                super::errors::ERR_SOURCE_CHANGED,
                "The delivery source changed after the proposal was made.",
            ));
        }
        Ok(super::flow_apply::SourceNow::File(flow_id)) => {
            return super::flow_apply::apply_flow_row(app, project, &flow_id, proposal, at);
        }
        Ok(super::flow_apply::SourceNow::Github) => {}
    }
    debug_assert_eq!(proposal.source, PlanSource::Github);
    match &proposal.rows[at].fields {
        RowFields::NewTask(_) | RowFields::ModifyTask(_) | RowFields::DropTask(_) => row_invalid(),
        RowFields::CreateIssue(fields) => match issue_write(proposal, at, fields) {
            Ok(write) => write_issue_row(app, write),
            Err(applied) => applied,
        },
        RowFields::ModifyIssue(fields) => match modify_write(proposal, at, fields) {
            Ok(write) => write_issue_row(app, write),
            Err(applied) => applied,
        },
        RowFields::CreateMilestone(fields) => {
            write_issue_row(app, create_milestone_write(proposal, at, fields))
        }
        RowFields::ModifyMilestone(fields) => match milestone_write(proposal, at, fields) {
            Ok(write) => write_issue_row(app, write),
            Err(applied) => applied,
        },
    }
}

/// MPR-FR-VMXC: an issue row needs a GitHub Project source with a valid
/// configuration, and a refusal leaves the row `waiting`. The write that follows
/// is final: its failure fails the row.
fn write_issue_row<R: tauri::Runtime>(app: &tauri::AppHandle<R>, write: RowWrite) -> Applied {
    let target = match delivery_target(app) {
        Ok(target) => target,
        Err(e) => return Applied::Refused(error(&e.code, &e.message)),
    };
    match apply_row(app, &target, &write) {
        Ok(done) => Applied::Done(Box::new(match write {
            // MPR-FR-CMLR, MPR-FR-MMLS: a milestone row names its milestone.
            RowWrite::CreateMilestone(_) | RowWrite::ModifyMilestone(_) => RowResult {
                milestone_number: Some(done.number.into()),
                milestone_url: done.url,
                applied_changes: matches!(write, RowWrite::ModifyMilestone(_))
                    .then_some(done.fields),
                ..RowResult::default()
            },
            _ => RowResult {
                issue_number: Some(done.number.into()),
                issue_url: done.url,
                applied_changes: matches!(write, RowWrite::Modify(_)).then_some(done.fields),
                ..RowResult::default()
            },
        })),
        // MPR-FR-VMXC: a configuration that is not valid is a refusal.
        Err(e) if is_configuration_error(&e.code) => Applied::Refused(error(&e.code, &e.message)),
        Err(mut e) => {
            let partial = e.take_partial();
            let cause = e.cause().map(str::to_string);
            let conflict = e.conflict.take().and_then(|c| {
                let field = c.field?;
                let shown = matches!(field.as_str(), "title" | "type" | "status");
                Some(Box::new(super::model::RowConflict {
                    current: c.current.filter(|_| shown),
                    field,
                }))
            });
            let mut error =
                RowError { code: e.code, message: e.message, cause, retryable: false, conflict };
            error.retryable = super::rules::retryable(&error);
            Applied::Failed(error, partial.map(Box::new))
        }
    }
}

/// MPR-FR-EQAX: the real number of the issue that the parent row created.
pub(super) fn parent_row_number(proposal: &MapPlanProposal, key: &str) -> Result<u64, Applied> {
    proposal
        .rows
        .iter()
        .find(|r| r.key == key)
        .and_then(|r| r.result.as_ref())
        .and_then(|r| r.issue_number.as_ref())
        .and_then(PlanNumber::as_u64)
        .ok_or_else(|| Applied::Refused(error(ERR_ROW_NOT_FOUND, "The parent row made no issue.")))
}

/// MPR-FR-MDAP: the real number of the milestone that the milestone row
/// created.
pub(super) fn milestone_row_number(proposal: &MapPlanProposal, key: &str) -> Result<u64, Applied> {
    proposal
        .rows
        .iter()
        .find(|r| r.key == key)
        .and_then(|r| r.result.as_ref())
        .and_then(|r| r.milestone_number.as_ref())
        .and_then(PlanNumber::as_u64)
        .ok_or_else(|| {
            Applied::Refused(error(ERR_ROW_NOT_FOUND, "The milestone row made no milestone."))
        })
}

/// MPR-FR-CMLR, MPR-FR-QMRT: the write of a new milestone. A retry looks for
/// the milestone that an earlier attempt made.
fn create_milestone_write(
    proposal: &MapPlanProposal,
    at: usize,
    fields: &CreateMilestoneFields,
) -> RowWrite {
    RowWrite::CreateMilestone(NewMilestoneRow {
        title: fields.title.clone(),
        description: fields.description.clone(),
        due: fields.due.clone(),
        release: fields.release.clone(),
        resume: milestone_resume(proposal, at),
    })
}

/// MPR-FR-QMRT: where the retry of a failed milestone create starts: from the
/// first attempt, else from the creation of the proposal. A first attempt has
/// no resume. Pure.
fn milestone_resume(proposal: &MapPlanProposal, at: usize) -> Option<MilestoneResume> {
    let row = &proposal.rows[at];
    if row.state != super::model::RowState::Failed {
        return None;
    }
    let since = row.progress.as_ref().and_then(|p| p.first_attempt_at.clone());
    Some(MilestoneResume {
        since: since.unwrap_or_else(|| proposal.created_at.clone()),
        taken: taken_milestones(proposal, at),
    })
}

/// MPR-FR-QMRT: the milestones that the other rows of the proposal made or
/// change, so a lookup for the row at `at` takes none of them. Pure.
fn taken_milestones(proposal: &MapPlanProposal, at: usize) -> Vec<u64> {
    let mut taken = Vec::new();
    let others = proposal.rows.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, r)| r);
    for row in others {
        taken.extend(row.result.as_ref().and_then(|r| r.milestone_number.as_ref()?.as_u64()));
        if let RowFields::ModifyMilestone(fields) = &row.fields {
            taken.extend(fields.number.as_u64());
        }
    }
    taken
}

/// MPR-FR-MMLS, MPR-FR-MSTL: the write of the changes of a milestone row.
fn milestone_write(
    proposal: &MapPlanProposal,
    at: usize,
    fields: &ModifyMilestoneFields,
) -> Result<RowWrite, Applied> {
    let invalid = || failed(ERR_ROW_INVALID, "The row holds a change that cannot be applied.");
    let mut row = MilestoneChangeRow {
        number: fields.number.as_u64().ok_or_else(invalid)?,
        base_updated_at: fields.base_updated_at.clone(),
        ..MilestoneChangeRow::default()
    };
    // MPR-FR-TVOR, GDP-FR-RXUD: a retry does not write a field again, and
    // checks the milestone against its `updated_at` after the last write.
    let progress = &proposal.rows[at].progress;
    if let Some(progress) = progress.as_ref().filter(|p| !p.fields_done.is_empty()) {
        row.fields_done = progress.fields_done.clone();
        if let Some(after) = &progress.updated_at_after {
            row.base_updated_at = after.clone();
        }
    }
    for change in &fields.changes {
        let text = || change.after.as_str().map(str::to_string);
        match change.field.as_str() {
            "title" => row.title = Some(text().ok_or_else(invalid)?),
            "description" => row.description = Some(text().ok_or_else(invalid)?),
            "due" => row.due = Some(if change.after.is_null() { None } else { text() }),
            // MPR-FR-ZSCK: the release line of the milestone (GDP-FR-LXYJ).
            "release" => row.release = Some(if change.after.is_null() { None } else { text() }),
            "state" => {
                row.state = Some(match change.after.as_str() {
                    Some("open") => MilestoneState::Open,
                    Some("closed") => MilestoneState::Closed,
                    _ => return Err(invalid()),
                })
            }
            _ => return Err(invalid()),
        }
    }
    Ok(RowWrite::ModifyMilestone(row))
}

/// MPR-FR-YCHW, MPR-FR-XTPU: a new issue, or the ticket that the row takes.
fn issue_write(
    proposal: &MapPlanProposal,
    at: usize,
    fields: &CreateIssueFields,
) -> Result<RowWrite, Applied> {
    match &fields.ticket {
        Some(ticket) => super::ticket::adopt_write(proposal, at, fields, ticket),
        None => create_write(proposal, at, fields),
    }
}

/// MPR-FR-YCHW, MPR-FR-EQAX: the write of a new issue. A parent row gives the
/// real number of the issue that it created.
fn create_write(
    proposal: &MapPlanProposal,
    at: usize,
    fields: &CreateIssueFields,
) -> Result<RowWrite, Applied> {
    let parent = match &fields.parent {
        None => None,
        Some(ParentRef::Issue(number)) => Some(number.as_u64().ok_or_else(row_invalid)?),
        Some(ParentRef::Row(key)) => Some(parent_row_number(proposal, key)?),
    };
    Ok(RowWrite::Create(NewIssueRow {
        title: fields.title.clone(),
        body: fields.body.clone(),
        issue_type: fields.issue_type.clone(),
        milestone: match &fields.milestone_row {
            Some(key) => Some(milestone_row_number(proposal, key)?),
            None => fields
                .milestone
                .as_ref()
                .map(|m| m.number.as_u64().ok_or_else(row_invalid))
                .transpose()?,
        },
        parent,
        labels: fields.labels.clone(),
        hld: fields.hld.clone().unwrap_or_default(),
        release: fields.release.clone(),
        priority: fields.priority,
        resume: create_resume(proposal, at),
        taken: taken_issues(proposal, at),
    }))
}

/// GDP-FR-LQWE, MPR-FR-CKKE: the issues that the other rows of the proposal
/// made or changed, so a lookup for the row at `at` takes none of them. Pure.
fn taken_issues(proposal: &MapPlanProposal, at: usize) -> Vec<u64> {
    let mut taken = Vec::new();
    let others = proposal.rows.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, r)| r);
    for row in others {
        taken.extend(row.result.as_ref().and_then(|r| r.issue_number.as_ref()?.as_u64()));
        taken.extend(row.progress.as_ref().and_then(|p| p.issue.as_ref()).map(|i| i.number));
        match &row.fields {
            RowFields::ModifyIssue(fields) => taken.extend(fields.number.as_u64()),
            RowFields::CreateIssue(fields) => {
                taken.extend(fields.ticket.as_ref().map(|t| t.number))
            }
            _ => {}
        }
    }
    taken
}

/// MPR-FR-SKZQ, MPR-FR-CKKE: where the retry of a failed create starts. A
/// first attempt has no resume. A retry with no known issue looks for one from
/// the first attempt, else from the creation of the proposal.
fn create_resume(proposal: &MapPlanProposal, at: usize) -> Option<CreateResume> {
    let row = &proposal.rows[at];
    if row.state != super::model::RowState::Failed {
        return None;
    }
    let progress = row.progress.clone().unwrap_or_default();
    Some(CreateResume {
        issue: progress.issue,
        since: progress.first_attempt_at.unwrap_or_else(|| proposal.created_at.clone()),
        titles: Vec::new(),
    })
}

/// MPR-FR-TVOR: the progress of a row after a failed attempt: what the attempt
/// wrote, over what earlier attempts wrote. Pure.
pub(super) fn merged_progress(
    before: Option<RowProgress>,
    partial: Option<Box<PartialWrite>>,
) -> Option<RowProgress> {
    let mut progress = before.unwrap_or_default();
    if let Some(partial) = partial.map(|p| *p) {
        if partial.issue.is_some() {
            progress.issue = partial.issue;
        }
        if !partial.fields_done.is_empty() {
            progress.fields_done = partial.fields_done;
        }
        if partial.updated_at_after.is_some() {
            progress.updated_at_after = partial.updated_at_after;
        }
    }
    (progress != RowProgress::default()).then_some(progress)
}

/// A number from a stored value: `7`, `{ "number": 7 }`, or `{ "issue": 7 }`.
/// `null` is `Some(None)`: the value is removed.
fn number_or_null(value: &serde_json::Value) -> Option<Option<u64>> {
    if value.is_null() {
        return Some(None);
    }
    let number = value
        .as_u64()
        .or_else(|| value.get("number").and_then(serde_json::Value::as_u64))
        .or_else(|| value.get("issue").and_then(serde_json::Value::as_u64))?;
    Some(Some(number))
}

/// MPR-FR-FBSH, MPR-FR-RTGH, MPR-FR-WBKZ: the write of the changes of a row.
/// A parent change that names a row of the proposal writes the real number of
/// the issue of that row (MPR-FR-EQAX).
fn modify_write(
    proposal: &MapPlanProposal,
    at: usize,
    fields: &ModifyIssueFields,
) -> Result<RowWrite, Applied> {
    let invalid = || failed(ERR_ROW_INVALID, "The row holds a change that cannot be applied.");
    let mut row = IssueChangeRow {
        number: fields.number.as_u64().ok_or_else(invalid)?,
        base_updated_at: fields.base_updated_at.clone(),
        ..IssueChangeRow::default()
    };
    // MPR-FR-SKZQ, GDP-FR-RXUD: a retry does not write a field again, and
    // checks the issue against its `updated_at` after the last write.
    let progress = &proposal.rows[at].progress;
    if let Some(progress) = progress.as_ref().filter(|p| !p.fields_done.is_empty()) {
        row.fields_done = progress.fields_done.clone();
        if let Some(after) = &progress.updated_at_after {
            row.base_updated_at = after.clone();
        }
    }
    for change in &fields.changes {
        row.before.push((change.field.clone(), change.before.clone()));
        let text = || change.after.as_str().map(str::to_string);
        match change.field.as_str() {
            "title" => row.title = Some(text().ok_or_else(invalid)?),
            "body" => row.body = Some(text().ok_or_else(invalid)?),
            "type" => row.issue_type = Some(text().ok_or_else(invalid)?),
            "milestone" => {
                row.milestone = Some(match change.after.get("row").and_then(|k| k.as_str()) {
                    Some(key) => Some(milestone_row_number(proposal, key)?),
                    None => number_or_null(&change.after).ok_or_else(invalid)?,
                })
            }
            "parent" => {
                row.parent = Some(match change.after.get("row").and_then(|k| k.as_str()) {
                    Some(key) => Some(parent_row_number(proposal, key)?),
                    None => number_or_null(&change.after).ok_or_else(invalid)?,
                })
            }
            "labels" => {
                row.labels_add = change.added.clone().unwrap_or_default();
                row.labels_remove = change.removed.clone().unwrap_or_default();
            }
            "status" => row.status = Some(text().ok_or_else(invalid)?),
            // MPR-FR-ZSCK: the plan fields, through `set_release`,
            // `set_priority`, and `set_hld` (GDP-FR-LXYJ, GDP-FR-JSPL,
            // GDP-FR-XLST).
            "release" => row.release = Some(if change.after.is_null() { None } else { text() }),
            "priority" => {
                let name = text().ok_or_else(invalid)?;
                row.priority = Some(Priority::parse(&name).ok_or_else(invalid)?);
            }
            "hld" => {
                let ids = change.after.as_array().ok_or_else(invalid)?;
                row.hld = Some(ids.iter().filter_map(|v| v.as_str().map(str::to_string)).collect());
            }
            "close" => {
                row.close = Some(match change.reason.as_deref() {
                    Some("completed") => CloseReason::Completed,
                    Some("not_planned") => CloseReason::NotPlanned,
                    _ => return Err(invalid()),
                })
            }
            _ => return Err(invalid()),
        }
    }
    Ok(RowWrite::Modify(row))
}

/// MPR-FR-XPXP: one task with the name and the prompt of the row, through the
/// task storage. It makes no request to GitHub. A task that cannot take its
/// prompt is taken back.
fn create_task<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project: &ProjectState,
    store: &RootFs,
    fields: &NewTaskFields,
) -> Applied {
    let fail = || failed(ERR_TASK_CREATE_FAILED, "The task could not be created.");
    let Ok(root) = project.require_root() else { return fail() };
    let Ok(created) = crate::tasks::create_task_impl(&root, Some(&fields.name), None) else {
        return fail();
    };
    let id = created.task.id.clone();
    if crate::tasks::save_task_file_impl(&root, &id, &created.file, &fields.body).is_err() {
        let _ = crate::tasks::delete_task_impl(&root, store, &id);
        return fail();
    }
    crate::tasks::git_storage::ensure_private_ignored(&root);
    crate::tasks::announce(app, crate::tasks::TaskChange::to(&id, vec![created.file]));
    crate::synthesis_store::state::share_task(app, &id);
    Applied::Done(Box::new(RowResult { task_id: Some(id), ..RowResult::default() }))
}
