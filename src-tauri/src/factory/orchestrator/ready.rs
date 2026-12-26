//! FOR-FR-JNUT to FOR-FR-MNAD: on a GitHub plan, Ready means approved. The one
//! place that keeps the approval of an item and its `Status` together: a
//! status that the author sets gives or removes the approval, and an approval
//! or a revoke of the author sets the status.

use std::collections::HashSet;

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::delivery::github::edits::{apply_edit_seen, GithubDeliveryEdit, SeenValue};
use crate::delivery::github::plan::{parse_item_id, PlanRef};
use crate::delivery::github::plan_reads::read_plan_issue_blocking;
use crate::delivery::github::ready::{issue_status, IssueStatus};
use crate::delivery::github::ERR_CHANGED_ON_TRACKER;
use crate::delivery::DeliveryError;
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::{log_warn, Domain, LogBuffer};

use super::effects::FactoryEffects;
use super::model::{ApprovalState, FactoryItem};
use super::oplog::Op;
use super::ops_items::{approval_of, approve_at, put_approval, revoke_impl};
use super::snapshot::{view_of, Snapshot};

/// FOR contract surface `ApprovalAnswer`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalAnswer {
    #[serde(flatten)]
    pub item: FactoryItem,
    /// FOR-FR-AXWL: the approval is as asked, and the status is not written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_error: Option<FactoryError>,
}

/// FOR contract surface `ReadyEffect` (FOR-FR-MNAD).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadyEffect {
    pub status: Option<String>,
    pub approves: bool,
    pub starts_run: bool,
}

/// FOR-FR-JNUT, FOR-FR-SGCY, FOR-FR-MQAK: follow a `Status` that the author
/// wrote. Answers why the item is not approved, or not revoked, or `None`.
pub fn follow_status<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    before: Option<&str>,
    after: &str,
) -> Option<FactoryError> {
    let run = || -> Result<(), FactoryError> {
        let Some(IssueStatus { field, .. }) =
            issue_status(app, item_id).map_err(FactoryError::from_delivery)?
        else {
            return Ok(());
        };
        let to_ready = field.is_ready(Some(after));
        let from_ready = field.is_ready(before) && field.is_before(after);
        if !to_ready && !from_ready {
            return Ok(());
        }
        let snapshot = Snapshot::take(app, effects)?;
        // FOR-FR-JNUT: a milestone and an epic take no approval.
        if snapshot
            .plan
            .item(item_id)
            .is_none_or(|i| i.kind.is_container() && i.kind != Kind::Feature)
        {
            return Ok(());
        }
        if to_ready {
            approve_at(app, buffer, effects, item_id, None)?;
        } else if snapshot.store.approval(item_id).is_some() {
            revoke_impl(app, buffer, effects, item_id)?;
        }
        Ok(())
    };
    let error = run().err()?;
    log_warn(
        app,
        buffer,
        &[Domain::Backend],
        "factory approval does not follow the status",
        crate::log_fields! { "item_id" => item_id, "code" => &error.code },
    );
    Some(error)
}

/// FOR-FR-VFMY: approve, and then set the Ready status.
pub fn approve_and_mark<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    plan_revision: &str,
) -> Result<ApprovalAnswer, FactoryError> {
    approve_at_and_mark(app, buffer, effects, item_id, Some(plan_revision))
}

/// [`approve_and_mark`], which with no revision approves the item of the plan
/// as it is now (FOR-FR-FDHE: the action that made the plan current).
pub(super) fn approve_at_and_mark<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    plan_revision: Option<&str>,
) -> Result<ApprovalAnswer, FactoryError> {
    let item = approve_at(app, buffer, effects, item_id, plan_revision)?;
    let status_error = mark(app, buffer, item_id, |now| {
        let waits = now.status.as_deref().is_none_or(|s| now.field.is_before(s));
        (now.open && waits).then(|| now.field.name().to_string())
    });
    Ok(ApprovalAnswer { item, status_error })
}

/// FOR-FR-VFMY: revoke, and then set the first status where the issue is
/// still Ready.
pub fn revoke_and_mark<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
) -> Result<ApprovalAnswer, FactoryError> {
    let item = revoke_impl(app, buffer, effects, item_id)?;
    let status_error = mark(app, buffer, item_id, |now| {
        let ready = now.field.is_ready(now.status.as_deref());
        let first = now.field.first();
        (now.open && ready && first != now.field.name()).then(|| first.to_string())
    });
    Ok(ApprovalAnswer { item, status_error })
}

/// Write the status that `wanted` gives for the issue, or nothing where it
/// gives none. The edit names the status that the decision was made on. Where
/// GitHub holds another one by then, the decision is made again, once.
fn mark<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    item_id: &str,
    wanted: impl Fn(&IssueStatus) -> Option<String>,
) -> Option<FactoryError> {
    let write = || -> Result<(), DeliveryError> {
        if issue_status(app, item_id)?.is_none() {
            return Ok(());
        }
        // The read cache can be old, so the decision is made on what GitHub holds.
        if let Some(PlanRef::Issue(number)) = parse_item_id(item_id) {
            if let Some(error) = read_plan_issue_blocking(app, number)?.error {
                return Err(error);
            }
        }
        let Some(now) = issue_status(app, item_id)? else { return Ok(()) };
        let Some(status) = wanted(&now) else { return Ok(()) };
        let edit = GithubDeliveryEdit::SetStatus {
            item_id: item_id.to_string(),
            status,
            updated_at: String::new(),
        };
        apply_edit_seen(app, edit, Some(SeenValue { value: now.status })).map(|_| ())
    };
    let error = match write() {
        Err(e) if e.code == ERR_CHANGED_ON_TRACKER => write(),
        done => done,
    }
    .err()?;
    log_warn(
        app,
        buffer,
        &[Domain::Backend],
        "factory status does not follow the approval",
        crate::log_fields! { "item_id" => item_id, "code" => &error.code },
    );
    Some(FactoryError::from_delivery(error))
}

/// FOR-FR-MNAD: `get_ready_effect(item_id)`.
pub fn effect_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
) -> Result<ReadyEffect, FactoryError> {
    let op = Op::start(app, buffer, "get_ready_effect");
    let run = || {
        let Some(now) = issue_status(app, item_id).map_err(FactoryError::from_delivery)? else {
            return Ok(ReadyEffect::default());
        };
        let status = Some(now.field.name().to_string());
        let snapshot = Snapshot::take(app, effects)?;
        let approved =
            snapshot.view.item(item_id).is_some_and(|i| i.approval == ApprovalState::Approved);
        let approval = match approval_of(&snapshot, item_id) {
            Ok(approval) if !approved => approval,
            _ => return Ok(ReadyEffect { status, ..ReadyEffect::default() }),
        };
        let mut store = snapshot.store.clone();
        put_approval(&mut store, approval);
        let after = view_of(
            &snapshot.root,
            &snapshot.plan,
            &store,
            &snapshot.settings,
            &snapshot.runs,
            &snapshot.fingerprints,
            &snapshot.gated,
        );
        let due: HashSet<&String> = snapshot.view.auto_start.iter().collect();
        let starts_run = after.auto_start.iter().any(|id| !due.contains(id));
        Ok(ReadyEffect { status, approves: true, starts_run })
    };
    let effect: ReadyEffect = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "item_id" => item_id,
        "approves" => effect.approves,
        "starts_run" => effect.starts_run,
    });
    Ok(effect)
}
