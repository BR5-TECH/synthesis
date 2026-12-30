//! A row that takes an existing ticket into the plan (`MPR-map-plan-proposals.md`
//! MPR-FR-XTPU to MPR-FR-QQCB, MPR-FR-VIAQ).
//!
//! The row is a `create_issue` row with a [`TicketRef`]: the ticket as it was at
//! the proposal. The fields of the row are the ticket as it will be. The accept
//! writes only the fields that differ, so an edit that gives a value of the ticket
//! back writes nothing for it.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::applying::{milestone_row_number, parent_row_number, row_invalid, Applied};
use super::model::{CreateIssueFields, MapPlanProposal, MilestoneRef, ParentRef, PlanNumber};
use crate::delivery::github::edits::{IssueChangeRow, RowWrite};

/// MPR-FR-XTPU: an issue of the repository as it was at the proposal. A milestone
/// or a parent that the plan does not hold is left out (PPT-FR-MADM).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TicketRef {
    pub number: u64,
    pub url: String,
    pub title: String,
    /// The body less its HLD line.
    pub body: String,
    #[serde(default, rename = "type")]
    pub issue_type: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub milestone: Option<MilestoneRef>,
    #[serde(default)]
    pub parent: Option<PlanNumber>,
    /// The number of a milestone that the plan does not hold (PPT-FR-MADM). Only the
    /// compare of MPR-FR-GCDK reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_milestone: Option<u64>,
    /// The same for a parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_parent: Option<u64>,
    #[serde(default)]
    pub hld: Vec<String>,
    pub updated_at: String,
    /// The ticket was a plan item with no task.
    #[serde(default)]
    pub in_plan: bool,
}

/// Line endings and the space at the end say nothing about a text.
fn same_text(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.replace("\r\n", "\n").trim_end().to_string();
    plain(a) == plain(b)
}

fn numbered(milestone: &Option<MilestoneRef>) -> Result<Option<u64>, Applied> {
    milestone.as_ref().map(|m| m.number.as_u64().ok_or_else(row_invalid)).transpose()
}

/// MPR-FR-XTPU, MPR-FR-GCDK, MPR-FR-BLSS: the write of a row with a ticket. The title
/// and the body are compared with GitHub also where the row keeps them, because the
/// author read them.
pub(super) fn adopt_write(
    proposal: &MapPlanProposal,
    at: usize,
    fields: &CreateIssueFields,
    ticket: &TicketRef,
) -> Result<RowWrite, Applied> {
    let mut before: Vec<(String, Value)> =
        vec![("title".into(), json!(ticket.title)), ("body".into(), json!(ticket.body))];
    let mut row = IssueChangeRow {
        number: ticket.number,
        base_updated_at: ticket.updated_at.clone(),
        ..IssueChangeRow::default()
    };
    if fields.title != ticket.title {
        row.title = Some(fields.title.clone());
    }
    let body = fields.body.clone().unwrap_or_default();
    if !same_text(&body, &ticket.body) {
        row.body = Some(body);
    }
    if fields.issue_type != ticket.issue_type {
        row.issue_type.clone_from(&fields.issue_type);
        before.push(("type".into(), json!(ticket.issue_type)));
    }
    let milestone = match &fields.milestone_row {
        Some(key) => Some(milestone_row_number(proposal, key)?),
        None => numbered(&fields.milestone)?,
    };
    let old = numbered(&ticket.milestone)?;
    if milestone != old {
        row.milestone = Some(milestone);
        let was = old.or(ticket.other_milestone);
        before.push(("milestone".into(), was.map_or(Value::Null, |n| json!({ "number": n }))));
    }
    let parent = match &fields.parent {
        None => None,
        Some(ParentRef::Issue(number)) => Some(number.as_u64().ok_or_else(row_invalid)?),
        Some(ParentRef::Row(key)) => Some(parent_row_number(proposal, key)?),
    };
    let old = ticket.parent.as_ref().and_then(PlanNumber::as_u64);
    if parent != old {
        row.parent = Some(parent);
        let was = old.or(ticket.other_parent);
        before.push(("parent".into(), was.map_or(Value::Null, |n| json!({ "issue": n }))));
    }
    let held = |label: &String| ticket.labels.iter().any(|l| l.eq_ignore_ascii_case(label));
    row.labels_add = fields.labels.iter().filter(|l| !held(l)).cloned().collect();
    row.release = fields.release.clone().map(Some);
    row.priority = fields.priority;
    let hld = fields.hld.clone().unwrap_or_default();
    if hld != ticket.hld {
        row.hld = Some(hld);
    }
    row.before = before;
    if let Some(progress) = &proposal.rows[at].progress {
        row.fields_done.clone_from(&progress.fields_done);
        if let Some(after) = &progress.updated_at_after {
            row.base_updated_at.clone_from(after);
        }
    }
    Ok(RowWrite::Adopt(row))
}

#[cfg(test)]
impl TicketRef {
    /// The ticket of an issue of the fake tracker.
    pub fn of_issue(issue: &crate::delivery::github::adapter::TrackerIssue, in_plan: bool) -> Self {
        TicketRef {
            number: issue.number,
            url: issue.url.clone(),
            title: issue.title.clone(),
            body: issue.body.clone(),
            issue_type: issue.issue_type.clone(),
            labels: issue.labels.clone(),
            milestone: None,
            other_milestone: None,
            other_parent: None,
            parent: issue.parent.as_ref().map(|p| p.number.into()),
            hld: Vec::new(),
            updated_at: issue.updated_at.clone(),
            in_plan,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: &str = include_str!("../../../src/state/mapPlan/ticket.cases.json");

    /// `base` with the keys of `over`.
    fn with(base: &Value, over: &Value) -> Value {
        let mut value = base.clone();
        value.as_object_mut().unwrap().extend(over.as_object().cloned().unwrap_or_default());
        value
    }

    // MPR-FR-XTPU: the accept writes the fields that the page shows as changed. The page
    // reads the same cases (ticket.test.ts).
    #[test]
    fn a_row_writes_what_differs_from_its_ticket() {
        let file: Value = serde_json::from_str(CASES).unwrap();
        for case in file["cases"].as_array().unwrap() {
            let ticket = with(&file["ticket"], &case["ticket"]);
            let row = with(&with(&file["row"], &case["row"]), &json!({ "ticket": ticket }));
            let fields: CreateIssueFields = serde_json::from_value(row).unwrap();
            let ticket = fields.ticket.clone().unwrap();
            let proposal: MapPlanProposal = serde_json::from_value(json!({
                "id": "p", "discussionId": "d", "commentId": "c", "createdAt": "2026-01-01T00:00:00Z",
                "rows": [{ "key": "t", "kind": "create_issue", "state": "waiting", "fields": fields }],
            }))
            .unwrap();
            let Ok(RowWrite::Adopt(w)) = adopt_write(&proposal, 0, &fields, &ticket) else {
                panic!("{case}")
            };
            let changed: Vec<&str> = [
                ("title", w.title.is_some()),
                ("type", w.issue_type.is_some()),
                ("milestone", w.milestone.is_some()),
                ("parent", w.parent.is_some()),
                ("labels", !w.labels_add.is_empty()),
                ("release", w.release.is_some()),
                ("priority", w.priority.is_some()),
                ("hld", w.hld.is_some()),
                ("body", w.body.is_some()),
            ]
            .into_iter()
            .filter_map(|(name, on)| on.then_some(name))
            .collect();
            assert_eq!(json!(changed), case["changed"], "{}", case["name"]);
        }
    }
}
