//! GPP-FR-VXSB, FOR-FR-JNUT to FOR-FR-VFMY: where an issue of the plan is
//! relative to the resolved Ready status, in the order of the Status field.

use super::plan::{parse_item_id, PlanRef};
use super::*;
use crate::github_polling::eligibility::resolve_status;
use crate::github_polling::records::READY;

/// The options of the Status field, with the place of the Ready status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadyField {
    options: Vec<String>,
    ready: usize,
}

impl ReadyField {
    fn of(read: &TrackerRead, statuses: &StatusNames) -> Option<Self> {
        let field = read.project.status_field.as_ref()?.as_polling();
        let name = resolve_status(
            &field.options,
            statuses.ready.as_deref(),
            READY,
            statuses.in_progress.as_deref(),
        )?
        .name
        .clone();
        let options: Vec<String> = field.options.into_iter().map(|o| o.name).collect();
        let ready = options.iter().position(|o| *o == name)?;
        Some(Self { options, ready })
    }

    /// The name of the option that is the Ready status.
    pub fn name(&self) -> &str {
        &self.options[self.ready]
    }

    /// The first option of the field.
    pub fn first(&self) -> &str {
        &self.options[0]
    }

    /// The place of a status, compared as GDP-FR-KOWL compares it.
    fn rank(&self, status: &str) -> Option<usize> {
        self.options.iter().position(|o| o.eq_ignore_ascii_case(status.trim()))
    }

    pub fn is_ready(&self, status: Option<&str>) -> bool {
        status.and_then(|s| self.rank(s)) == Some(self.ready)
    }

    /// Whether the status is an option before Ready.
    pub fn is_before(&self, status: &str) -> bool {
        self.rank(status).is_some_and(|at| at < self.ready)
    }
}

/// An issue of the plan as the read cache holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueStatus {
    pub field: ReadyField,
    pub status: Option<String>,
    pub open: bool,
}

/// The status of an issue of the plan, from the read cache. `None` where the
/// plan is not on GitHub, where the item is no issue of it, or where the
/// Status field has no option that is the Ready status.
pub fn issue_status<R: Runtime>(
    app: &AppHandle<R>,
    item_id: &str,
) -> Result<Option<IssueStatus>, DeliveryError> {
    let Some(PlanRef::Issue(number)) = parse_item_id(item_id) else { return Ok(None) };
    let target = match delivery_target(app) {
        Ok(target) => target,
        Err(e) if e.code == ERR_NOT_GITHUB_SOURCE => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(read) = cached(app, &target)? else { return Ok(None) };
    let (Some(field), Some(issue)) = (ReadyField::of(&read, &target.statuses), read.issue(number))
    else {
        return Ok(None);
    };
    let open = issue.state == "open";
    Ok(Some(IssueStatus { field, status: read.status_of(number).map(str::to_string), open }))
}

/// GDP-FR-FDHQ: the answer of an edit: the plan, and the refusal of the
/// approval that a Ready status asks for.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditAnswer {
    #[serde(flatten)]
    pub plan: GithubDeliveryPlan,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_error: Option<crate::factory::FactoryError>,
}

/// GDP-FR-FDHQ: apply one edit of the author. A `set_status` that is written
/// goes to the orchestrator, which approves or revokes (FOR-FR-JNUT).
pub fn apply_author_edit<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn crate::factory::orchestrator::effects::FactoryEffects<R>,
    edit: edits::GithubDeliveryEdit,
    seen: Option<edits::SeenValue>,
) -> Result<EditAnswer, DeliveryError> {
    let moved = match &edit {
        edits::GithubDeliveryEdit::SetStatus { item_id, status, .. } => {
            let before = match &seen {
                Some(seen) => seen.value.clone(),
                None => issue_status(app, item_id)?.and_then(|s| s.status),
            };
            Some((item_id.clone(), before, status.clone()))
        }
        _ => None,
    };
    let (plan, _) = edits::apply_edit_seen(app, edit, seen)?;
    let approval_error = moved.and_then(|(item_id, before, after)| {
        crate::factory::orchestrator::ready::follow_status(
            app,
            buffer_of(app),
            effects,
            &item_id,
            before.as_deref(),
            &after,
        )
    });
    Ok(EditAnswer { plan, approval_error })
}
