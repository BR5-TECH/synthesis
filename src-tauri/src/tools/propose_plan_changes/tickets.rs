//! The rows of `propose_plan_changes` that take an existing ticket into the plan
//! (`PPT-propose-plan-changes-tool.md` PPT-FR-OIMA to PPT-FR-WGHH).
//!
//! The ticket is read from GitHub in the call. The fields of the row start from
//! it, so a value of the model is a proposed change of the ticket.

use std::collections::HashMap;

use rig::tool::ToolErrorKind;

use super::basis::{Basis, Plan};
use super::rows::{given, invalid, Needs};
use super::PlanRowArg;
use crate::delivery::github::adapter::TicketDetail;
use crate::delivery::github::plan_fields::split_hld;
use crate::delivery::github::tickets::{self, TicketError, TicketPlace, TicketReference};
use crate::delivery::settings::{IssueKind, TypeMapping};
use crate::map_plan::{CreateIssueFields, MilestoneRef, ParentRef, TicketRef};
use crate::tools::plan_refusals::PlanRefusal;

/// A ticket as GitHub holds it now, with its place in the plan.
#[derive(Clone, Debug)]
pub struct TicketFacts {
    pub detail: TicketDetail,
    pub place: TicketPlace,
}

pub type Tickets = HashMap<u64, Result<TicketFacts, TicketError>>;

/// PPT-FR-OIMA: the named tickets. It makes requests, so it runs off the async
/// runtime.
pub fn read<R: tauri::Runtime>(app: &tauri::AppHandle<R>, numbers: &[u64]) -> Tickets {
    let one = |number: &u64| {
        let read = tickets::read_ticket(app, &TicketReference::Number(*number)).map(|detail| {
            let place = tickets::place_of(app, *number, &detail.issue.url);
            TicketFacts { detail, place }
        });
        (*number, read)
    };
    numbers.iter().map(one).collect()
}

/// PPT-FR-SQOK: two rows of the proposal take the same ticket.
pub fn takes_one_twice(needs: &Needs) -> bool {
    let numbers: std::collections::HashSet<&u64> = needs.ticket_rows.values().collect();
    numbers.len() < needs.ticket_rows.len()
}

/// PPT-FR-HVOO: the Type of each row with a ticket whose arguments give none, so
/// that a `new_task` row knows what it belongs to.
pub fn fill_types(needs: &mut Needs, tickets: &Tickets) {
    for (key, number) in &needs.ticket_rows {
        let Some(Ok(facts)) = tickets.get(number) else { continue };
        let named = needs.create_types.entry(key.clone()).or_default();
        if named.is_none() {
            named.clone_from(&facts.detail.issue.issue_type);
        }
    }
}

fn unreadable(at: usize, number: u64, error: TicketError) -> PlanRefusal {
    match error {
        TicketError::Missing | TicketError::PullRequest | TicketError::AnotherRepository => {
            PlanRefusal::new(
                ToolErrorKind::NotFound,
                "not_a_ticket",
                true,
                format!("Row {at}: issue number {number} is not an issue of the repository of this project. Read the ticket with `read_ticket`."),
            )
        }
        TicketError::NoRepository | TicketError::Unreadable => PlanRefusal::new(
            ToolErrorKind::Other,
            "ticket_not_readable",
            true,
            format!("Row {at}: ticket {number} could not be read from GitHub."),
        ),
    }
}

/// PPT-FR-SQOK: the ticket of the row, where it can become a plan item.
pub fn facts_of<'a>(
    row: &PlanRowArg,
    at: usize,
    basis: &'a Basis,
) -> Result<Option<&'a TicketFacts>, PlanRefusal> {
    let Some(number) = row.from_ticket else { return Ok(None) };
    let read = basis.tickets.get(&number).ok_or(TicketError::Unreadable);
    let facts = read
        .and_then(|r| r.as_ref().map_err(|e| *e))
        .map_err(|error| unreadable(at, number, error))?;
    if facts.detail.issue.state != "open" {
        return Err(invalid(
            "ticket_is_closed",
            format!("Row {at}: ticket {number} is closed. Tell the author."),
        ));
    }
    // A Flow item that names the ticket is the ticket in the plan already.
    let flow_item = matches!(basis.plan, Plan::Flow(_)) && facts.place.item.is_some();
    if flow_item || !facts.place.tasks.is_empty() {
        return Err(invalid(
            "ticket_is_planned",
            format!("Row {at}: ticket {number} has its work or its plan item already. Read it with `read_ticket`. For more work of it, name its plan item in the `parent_issue` of a `new_task` row."),
        ));
    }
    Ok(Some(facts))
}

/// PPT-FR-MADM, PPT-FR-HVOO: the Type that the ticket has after the row, `named` or
/// its own. A task needs its one `new_task` row.
pub fn type_of(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    facts: &TicketFacts,
    named: Option<String>,
) -> Result<Option<String>, PlanRefusal> {
    let number = facts.detail.issue.number;
    let issue_type = named.or_else(|| facts.detail.issue.issue_type.clone());
    let TypeMapping::Kind(kind) = basis.settings.map_type(issue_type.as_deref()) else {
        return Err(invalid(
            "ticket_needs_type",
            format!("Row {at}: ticket {number} has no Type that the plan knows. Give the `type` that fits what it asks for."),
        ));
    };
    let has_task = basis.first_tasks.contains_key(row.key.trim());
    if kind == IssueKind::Task && !has_task && row.ticket_only != Some(true) {
        return Err(invalid(
            "task_needs_text",
            format!("Row {at}: ticket {number} is a task, so give its text in one `new_task` row that names this row in `parent_row`. Use `ticket_only` only when the author asked for a ticket with no text for an agent."),
        ));
    }
    Ok(issue_type)
}

/// PPT-FR-GOCD, PPT-FR-MADM: put the values of the ticket under `fields`, which hold
/// what the model gave. A milestone and a parent that the plan does not hold stay
/// on the ticket and are not shown.
pub fn over_ticket(
    row: &PlanRowArg,
    basis: &Basis,
    facts: &TicketFacts,
    mut fields: CreateIssueFields,
) -> CreateIssueFields {
    let issue = &facts.detail.issue;
    let (body, hld) = split_hld(&issue.body);
    let (milestone, parent) = match &basis.plan {
        Plan::Flow(_) | Plan::None => (None, None),
        Plan::Github(plan) => {
            let milestone = plan.milestones.iter().find(|m| Some(m.number) == issue.milestone);
            let parent = issue.parent.as_ref().map(|p| p.number);
            (
                milestone.map(|m| MilestoneRef { number: m.number.into(), title: m.title.clone() }),
                parent.filter(|n| plan.plan_numbers.contains(n)).map(Into::into),
            )
        }
    };
    let on_github = matches!(basis.plan, Plan::Github(_));
    let ticket = TicketRef {
        other_milestone: issue.milestone.filter(|_| on_github && milestone.is_none()),
        other_parent: issue
            .parent
            .as_ref()
            .map(|p| p.number)
            .filter(|_| on_github && parent.is_none()),
        number: issue.number,
        url: issue.url.clone(),
        title: issue.title.clone(),
        body,
        issue_type: issue.issue_type.clone(),
        labels: issue.labels.clone(),
        milestone,
        parent,
        hld: hld.unwrap_or_default(),
        updated_at: issue.updated_at.clone(),
        in_plan: facts.place.item.is_some(),
    };
    if given(&row.title).is_none() {
        fields.title.clone_from(&ticket.title);
    }
    if row.body.is_none() {
        fields.body = Some(ticket.body.clone()).filter(|b| !b.trim().is_empty());
    }
    if row.milestone.is_none() && row.milestone_row.is_none() {
        fields.milestone.clone_from(&ticket.milestone);
    }
    if row.parent_issue.is_none() && row.parent_row.is_none() {
        fields.parent = ticket.parent.clone().map(ParentRef::Issue);
    }
    if row.hld.is_none() {
        fields.hld = Some(ticket.hld.clone()).filter(|h| !h.is_empty());
    }
    fields.ticket = Some(Box::new(ticket));
    fields
}
