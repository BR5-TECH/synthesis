//! The rows of `propose_plan_changes` for a `file` source
//! (`PPT-propose-plan-changes-tool.md` PPT-FR-DNJA, PPT-FR-UYZS).
//!
//! A row names Flow items by their ids, a milestone by the exact name of a
//! milestone item, and a Type of the Type mapping that maps to a kind. A
//! changed row records the value before of each changed field, as the one read
//! of the Flow file found it (MPR-FR-MYEN). Every function here is pure.

use serde_json::{json, Value};

use super::basis::Basis;
use super::milestones::{not_a_milestone_id, BAD_DUE};
use super::plan_fields::{field_changes, hld_of, priority_of, release_of};
use super::rows::{
    echo, given, invalid, no_change, not_a_plan_issue, unknown_milestone, waiting, OP_CREATE,
    OP_CREATE_MILESTONE, OP_MODIFY, OP_MODIFY_MILESTONE,
};
use super::{tickets, PlanRowArg};
use crate::flow_validation::model::{FlowDocument, Item, Kind};
use crate::map_plan::flow_rows::{field_value, item, kind_of_type, mapped_types};
use crate::map_plan::{
    CreateIssueFields, CreateMilestoneFields, MapPlanRow, MilestoneRef, ModifyIssueFields,
    ModifyMilestoneFields, ParentRef, RowChange, RowFields,
};
use crate::tools::plan_refusals::PlanRefusal;

fn unknown_type(name: &str) -> PlanRefusal {
    invalid(
        "unknown_type",
        format!("The Type {} does not map to a kind of the Flow plan.", echo(name)),
    )
}

/// PPT-FR-DNJA: a Type of the Type mapping that maps to a kind, in the
/// spelling of the mapping, with its kind.
fn type_of(basis: &Basis, name: &str) -> Result<(String, Kind), PlanRefusal> {
    let types = mapped_types(&basis.settings);
    let name = name.trim();
    let found = types
        .iter()
        .find(|t| t.as_str() == name)
        .or_else(|| types.iter().find(|t| t.eq_ignore_ascii_case(name)))
        .ok_or_else(|| unknown_type(name))?;
    let kind = kind_of_type(&basis.settings, found).ok_or_else(|| unknown_type(name))?;
    Ok((found.clone(), kind))
}

/// PPT-FR-DNJA: a milestone item by its exact name.
fn milestone_named(doc: &FlowDocument, name: &str) -> Result<MilestoneRef, PlanRefusal> {
    doc.items
        .iter()
        .filter(|i| i.kind == Kind::Milestone)
        .find(|i| i.name == name || i.name == name.trim())
        .map(|i| MilestoneRef { number: i.id.as_str().into(), title: i.name.clone() })
        .ok_or_else(|| unknown_milestone(name))
}

/// PIR-FR-RBCZ: a plan issue is an item that is not a milestone.
fn plan_issue<'a>(doc: &'a FlowDocument, id: &str) -> Option<&'a Item> {
    item(doc, id).filter(|i| i.kind != Kind::Milestone)
}

fn change(field: &str, before: Value, after: Value) -> RowChange {
    RowChange { field: field.to_string(), before, after, added: None, removed: None, reason: None }
}

/// PPT-FR-DNJA, PPT-FR-UYZS: one `waiting` row of a Flow plan.
pub fn build_flow_row(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    doc: &FlowDocument,
) -> Result<MapPlanRow, PlanRefusal> {
    let fields = match row.op.as_str() {
        OP_CREATE => RowFields::CreateIssue(create_issue(row, at, basis, doc)?),
        OP_MODIFY => RowFields::ModifyIssue(modify_issue(row, at, basis, doc)?),
        OP_CREATE_MILESTONE => RowFields::CreateMilestone(CreateMilestoneFields {
            title: given(&row.title).unwrap_or_default().to_string(),
            description: row.description.clone().filter(|d| !d.trim().is_empty()),
            due: row.due.clone().flatten().map(|d| d.trim().to_string()),
            release: release_of(row, at, true)?.flatten(),
        }),
        OP_MODIFY_MILESTONE => RowFields::ModifyMilestone(modify_milestone(row, at, basis, doc)?),
        _ => return Err(super::rows::bad_rows()),
    };
    Ok(waiting(&row.key, fields))
}

/// MPR-FR-PKMR: a new item. With no Type, the kind is the untyped choice, and a
/// `task` where that is unset.
fn create_issue(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    doc: &FlowDocument,
) -> Result<CreateIssueFields, PlanRefusal> {
    let named = given(&row.type_name).map(|name| type_of(basis, name)).transpose()?;
    // PPT-FR-WGHH.
    let ticket = tickets::facts_of(row, at, basis)?;
    let (issue_type, kind) = match (ticket, named) {
        (Some(ticket), named) => {
            let name = tickets::type_of(row, at, basis, ticket, named.map(|(name, _)| name))?;
            let kind = name.as_deref().and_then(|name| kind_of_type(&basis.settings, name));
            (name, kind.unwrap_or_else(|| untyped_kind(basis)))
        }
        (None, Some((name, kind))) => (Some(name), kind),
        (None, None) => (None, untyped_kind(basis)),
    };
    let milestone = match &row.milestone {
        Some(Some(name)) => Some(milestone_named(doc, name)?),
        _ => None,
    };
    let parent = match (&row.parent_issue, &row.parent_row) {
        (Some(Some(id)), _) => {
            let id = id.as_id();
            plan_issue(doc, &id).ok_or_else(|| not_a_plan_issue(&id))?;
            Some(ParentRef::Issue(id.into()))
        }
        (_, Some(key)) => Some(ParentRef::Row(key.trim().to_string())),
        _ => None,
    };
    if ticket.is_none() {
        super::changes::check_ticket(row, at, basis, issue_type.as_deref(), parent.as_ref())?;
    }
    let fields = CreateIssueFields {
        title: given(&row.title).unwrap_or_default().to_string(),
        body: row.body.clone().filter(|b| !b.trim().is_empty()),
        issue_type,
        milestone,
        milestone_row: row.milestone_row.as_ref().map(|k| k.trim().to_string()),
        parent,
        labels: Vec::new(),
        release: release_of(row, at, kind == Kind::Defect)?.flatten(),
        priority: priority_of(row)?,
        hld: hld_of(row, at, &basis.hld, &[])?.filter(|h| !h.is_empty()),
        ticket: None,
    };
    Ok(match ticket {
        Some(ticket) => tickets::over_ticket(row, basis, ticket, fields),
        None => fields,
    })
}

/// DSR-FR-MKIG: the kind of a row with no Type.
fn untyped_kind(basis: &Basis) -> Kind {
    basis
        .settings
        .untyped
        .and_then(|k| k.kind())
        .and_then(|k| Kind::parse(k.as_str()))
        .unwrap_or(Kind::Task)
}

/// MPR-FR-NXRM, MPR-FR-MYEN: a change to a plan issue of the Flow.
fn modify_issue(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    doc: &FlowDocument,
) -> Result<ModifyIssueFields, PlanRefusal> {
    let id = row.number.as_ref().map(|n| n.as_id()).unwrap_or_default();
    let current = plan_issue(doc, &id).ok_or_else(|| not_a_plan_issue(&id))?;
    let before = |field: &str| field_value(doc, &basis.settings, current, field);
    let mut changes: Vec<RowChange> = Vec::new();
    if let Some(title) = given(&row.title).filter(|t| *t != current.name) {
        changes.push(change("title", before("title"), json!(title)));
    }
    if let Some(body) = row.body.as_ref().filter(|b| json!(b) != before("body")) {
        changes.push(change("body", before("body"), json!(body)));
    }
    let mut kind = current.kind;
    if let Some(name) = given(&row.type_name) {
        let (name, next) = type_of(basis, name)?;
        if next != current.kind {
            changes.push(change("type", before("type"), json!(name)));
            kind = next;
        }
    }
    if let Some(key) = &row.milestone_row {
        changes.push(change("milestone", before("milestone"), json!({ "row": key.trim() })));
    } else if let Some(wanted) = &row.milestone {
        let after = match wanted {
            Some(name) => {
                let m = milestone_named(doc, name)?;
                json!({ "number": m.number, "title": m.title })
            }
            None => Value::Null,
        };
        if after != before("milestone") {
            changes.push(change("milestone", before("milestone"), after));
        }
    }
    let parent_after = match (&row.parent_issue, &row.parent_row) {
        (Some(Some(parent)), _) => {
            let parent = parent.as_id();
            plan_issue(doc, &parent).ok_or_else(|| not_a_plan_issue(&parent))?;
            if parent == current.id {
                return Err(super::rows::bad_rows());
            }
            Some(json!({ "issue": parent }))
        }
        (Some(None), _) => Some(Value::Null),
        (None, Some(key)) => Some(json!({ "row": key.trim() })),
        (None, None) => None,
    };
    if let Some(after) = parent_after.filter(|a| *a != before("parent")) {
        changes.push(change("parent", before("parent"), after));
    }
    let release = release_of(row, at, kind == Kind::Defect)?;
    changes.extend(field_changes(
        release,
        priority_of(row)?,
        hld_of(row, at, &basis.hld, current.hld.as_deref().unwrap_or(&[]))?,
        before,
    ));
    if changes.is_empty() {
        return Err(no_change(at, &current.id));
    }
    Ok(ModifyIssueFields {
        number: current.id.as_str().into(),
        title: current.name.clone(),
        base_updated_at: String::new(),
        changes,
    })
}

/// MPR-FR-NXRM, MPR-FR-MYEN: a change to a milestone item of the Flow. A Flow
/// milestone has no state (PPT-FR-DNJA).
fn modify_milestone(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    doc: &FlowDocument,
) -> Result<ModifyMilestoneFields, PlanRefusal> {
    let id = row.number.as_ref().map(|n| n.as_id()).unwrap_or_default();
    let m = item(doc, &id)
        .filter(|i| i.kind == Kind::Milestone)
        .ok_or_else(|| not_a_milestone_id(&id))?;
    let before = |field: &str| field_value(doc, &basis.settings, m, field);
    let mut changes: Vec<RowChange> = Vec::new();
    if let Some(title) = given(&row.title).filter(|t| *t != m.name) {
        changes.push(change("title", before("title"), json!(title)));
    }
    if let Some(description) = row.description.as_ref() {
        if json!(description) != before("description") {
            changes.push(change("description", before("description"), json!(description)));
        }
    }
    match &row.due {
        Some(Some(due)) if m.due.as_deref() != Some(due.trim()) => {
            if !super::milestones::valid_due(due.trim()) {
                return Err(invalid("bad_due", BAD_DUE));
            }
            changes.push(change("due", before("due"), json!(due.trim())));
        }
        Some(None) if m.due.is_some() => changes.push(change("due", before("due"), Value::Null)),
        _ => {}
    }
    changes.extend(field_changes(release_of(row, at, true)?, None, None, before));
    if changes.is_empty() {
        return Err(invalid(
            "no_change",
            format!("Row {at} changes nothing in milestone {} as it stands.", m.id),
        ));
    }
    // PIR-FR-ERTZ: the plan issues under the milestone, by delivery state.
    let hierarchy = crate::flow_validation::model::Hierarchy::new(&doc.items);
    let under: Vec<&Item> = doc
        .items
        .iter()
        .filter(|i| i.kind != Kind::Milestone && hierarchy.is_ancestor(&m.id, &i.id))
        .collect();
    let closed = under.iter().filter(|i| basis.closed_items.contains(&i.id)).count();
    Ok(ModifyMilestoneFields {
        number: m.id.as_str().into(),
        title: m.name.clone(),
        base_updated_at: String::new(),
        open_issues: (under.len() - closed) as u64,
        closed_issues: closed as u64,
        changes,
    })
}
