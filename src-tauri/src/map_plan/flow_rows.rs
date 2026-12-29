//! MPR-FR-PKMR to MPR-FR-MYEN: what an accepted row of a `file` source does to
//! the Flow document. Every function here is pure, so the tool that records a
//! row (`PPT-propose-plan-changes-tool.md` PPT-FR-UYZS) and the accept read the
//! value of a field by the same rule.
//!
//! A plan issue of a Flow is an item that is not a milestone. A row names a
//! Flow item by its id. The milestone of an item is its nearest milestone
//! ancestor, and its parent is its parent item where that item is not a
//! milestone.

use serde_json::{json, Value};

use super::errors::{ERR_CHANGED_ON_TRACKER, ERR_ROW_INVALID, ERR_TRACKER_ITEM_NOT_FOUND};
use super::model::{
    CreateIssueFields, CreateMilestoneFields, MapPlanProposal, ModifyIssueFields,
    ModifyMilestoneFields, ParentRef, PlanNumber, RowChange, RowError, RowFields, RowResult,
};
use crate::delivery::github::plan_fields::{ticket_url, with_ticket};
use crate::delivery::settings::{DeliverySettings, IssueKind, TypeMapping};
use crate::flow_validation::model::{FlowDocument, Hierarchy, Item, Kind, Priority};

/// DSR-FR-MKIG: the Flow kind of the Type `name`, where the Type mapping maps
/// it to a kind.
pub fn kind_of_type(settings: &DeliverySettings, name: &str) -> Option<Kind> {
    match settings.map_type(Some(name)) {
        TypeMapping::Kind(kind) => Kind::parse(kind.as_str()),
        TypeMapping::Excluded | TypeMapping::Unmapped => None,
    }
}

/// DSR-FR-ZJMC: the create Type of a Flow kind. A milestone has no Type.
pub fn type_of_kind(settings: &DeliverySettings, kind: Kind) -> Option<String> {
    let kind = IssueKind::ALL.into_iter().find(|k| k.as_str() == kind.as_str())?;
    Some(settings.create_types.of(kind).to_string())
}

/// MPR-FR-MYVF, PPT-FR-DNJA: the Types of the Type mapping that map to a kind:
/// the create Types, then the read entries that name a kind.
pub fn mapped_types(settings: &DeliverySettings) -> Vec<String> {
    let mut types: Vec<String> =
        IssueKind::ALL.iter().map(|k| settings.create_types.of(*k).to_string()).collect();
    for entry in &settings.read_entries {
        if entry.kind.kind().is_some() && !types.contains(&entry.type_name) {
            types.push(entry.type_name.clone());
        }
    }
    types
}

/// The item `id` of `doc`.
pub fn item<'a>(doc: &'a FlowDocument, id: &str) -> Option<&'a Item> {
    doc.items.iter().find(|i| i.id == id)
}

/// The nearest milestone ancestor of the item `id`.
pub fn milestone_of<'a>(doc: &'a FlowDocument, id: &str) -> Option<&'a Item> {
    let hierarchy = Hierarchy::new(&doc.items);
    hierarchy
        .ancestors(id)
        .into_iter()
        .filter_map(|a| item(doc, a))
        .find(|i| i.kind == Kind::Milestone)
}

/// The parent item of `of`, where that item is not a milestone.
pub fn parent_issue_of<'a>(doc: &'a FlowDocument, of: &Item) -> Option<&'a Item> {
    let parent = item(doc, of.parent_id.as_deref()?)?;
    (parent.kind != Kind::Milestone).then_some(parent)
}

/// MPR-FR-MYEN: the value of `field` of `of` as the Flow holds it, in the form
/// that a `RowChange` records as `before`.
pub fn field_value(
    doc: &FlowDocument,
    settings: &DeliverySettings,
    of: &Item,
    field: &str,
) -> Value {
    match field {
        "title" => json!(of.name),
        "body" | "description" => json!(of.description.clone().unwrap_or_default()),
        "type" => json!(type_of_kind(settings, of.kind)),
        "milestone" => match milestone_of(doc, &of.id) {
            Some(m) => json!({ "number": m.id, "title": m.name }),
            None => Value::Null,
        },
        "parent" => match parent_issue_of(doc, of) {
            Some(p) => json!({ "issue": p.id }),
            None => Value::Null,
        },
        "due" => json!(of.due),
        "release" => json!(of.release),
        "priority" => json!(of.priority.map(Priority::as_str)),
        "hld" => json!(of.hld.clone().unwrap_or_default()),
        _ => Value::Null,
    }
}

/// FGV-FR-01: the id prefix of each kind, as in the example of the schema and
/// as the Flow editor makes them.
fn prefix(kind: Kind) -> &'static str {
    match kind {
        Kind::Milestone => "m",
        Kind::Epic => "ep",
        Kind::Feature => "f",
        Kind::Task => "t",
        Kind::Defect => "x",
    }
}

/// The characters of a new id. `0`, `1`, `l`, and `o` read like each other.
const ID_CHARS: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";

/// How many random characters a new id has.
const ID_LENGTH: usize = 6;

/// FGV-FR-ZOTK: a new item id: the prefix of the kind and six random characters.
/// Two people who work at the same time so give no id to two items, and their
/// plans can be merged (SBY-FR-HVQI).
pub fn new_item_id(doc: &FlowDocument, kind: Kind) -> String {
    new_id(doc, prefix(kind))
}

/// [`new_item_id`] for an edge.
pub fn new_edge_id(doc: &FlowDocument) -> String {
    new_id(doc, "e")
}

fn new_id(doc: &FlowDocument, prefix: &str) -> String {
    loop {
        let bytes = uuid::Uuid::new_v4().into_bytes();
        // The version and the variant of a UUID stand in the bytes 6 and 8.
        let random = bytes[..ID_LENGTH].iter().map(|b| char::from(ID_CHARS[usize::from(b % 32)]));
        let id = format!("{prefix}-{}", random.collect::<String>());
        if !doc.items.iter().any(|i| i.id == id) && !doc.edges.iter().any(|e| e.id == id) {
            return id;
        }
    }
}

fn row_error(code: &str, message: &str) -> RowError {
    RowError { code: code.to_string(), message: message.to_string(), ..RowError::default() }
}

fn invalid() -> RowError {
    row_error(ERR_ROW_INVALID, "The row holds a change that cannot be applied.")
}

fn not_found() -> RowError {
    row_error(ERR_TRACKER_ITEM_NOT_FOUND, "The item is no longer in the Flow.")
}

fn changed() -> RowError {
    row_error(ERR_CHANGED_ON_TRACKER, "The item changed in the Flow after the proposal.")
}

/// The Flow item id that a row of the proposal made: an issue or a milestone.
fn made_by_row(proposal: &MapPlanProposal, key: &str, milestone: bool) -> Result<String, RowError> {
    let result = proposal.rows.iter().find(|r| r.key == key).and_then(|r| r.result.as_ref());
    let made = if milestone {
        result.and_then(|r| r.milestone_number.as_ref())
    } else {
        result.and_then(|r| r.issue_number.as_ref())
    };
    made.and_then(PlanNumber::as_id).map(str::to_string).ok_or_else(invalid)
}

/// An id from a stored value: `"t1"`, `{ "number": "m1" }`, or `{ "issue": "t1" }`,
/// or a row of the proposal as `{ "row": key }`. `null` is `Ok(None)`.
fn id_of(
    proposal: &MapPlanProposal,
    value: &Value,
    milestone: bool,
) -> Result<Option<String>, RowError> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some(key) = value.get("row").and_then(Value::as_str) {
        return made_by_row(proposal, key, milestone).map(Some);
    }
    value
        .as_str()
        .or_else(|| value.get("number").and_then(Value::as_str))
        .or_else(|| value.get("issue").and_then(Value::as_str))
        .map(|id| Some(id.to_string()))
        .ok_or_else(invalid)
}

/// FOR-FR-YVYL: the first paragraph of `body`: its lines up to the first
/// blank line, with the blank lines before it removed.
pub fn first_paragraph(body: &str) -> String {
    let lines: Vec<&str> = body
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| !l.trim().is_empty())
        .collect();
    lines.join("\n").trim().to_string()
}

/// MPR-FR-PKMR, MPR-FR-GZSQ: the new item of a `create_issue` row. Its
/// description is the whole body, so the stories of a feature are in it.
fn create_issue(
    doc: &mut FlowDocument,
    settings: &DeliverySettings,
    proposal: &MapPlanProposal,
    fields: &CreateIssueFields,
) -> Result<RowResult, RowError> {
    // DSR-FR-MKIG: the kind comes from the Type. A row with no Type takes the
    // untyped choice, and a `task` where that is unset.
    let kind = match fields.issue_type.as_deref() {
        Some(name) => kind_of_type(settings, name).ok_or_else(invalid)?,
        None => settings
            .untyped
            .and_then(|k| k.kind())
            .and_then(|k| Kind::parse(k.as_str()))
            .unwrap_or(Kind::Task),
    };
    let parent = match &fields.parent {
        Some(ParentRef::Issue(n)) => Some(n.as_id().ok_or_else(invalid)?.to_string()),
        Some(ParentRef::Row(key)) => Some(made_by_row(proposal, key, false)?),
        None => match (&fields.milestone_row, &fields.milestone) {
            (Some(key), _) => Some(made_by_row(proposal, key, true)?),
            (None, Some(m)) => Some(m.number.as_id().ok_or_else(invalid)?.to_string()),
            (None, None) => None,
        },
    };
    let mut description = fields.body.clone().filter(|b| !b.trim().is_empty());
    let mut issue_url = None;
    if let Some(ticket) = &fields.ticket {
        // MPR-FR-VIAQ: one item for one ticket.
        let same = |i: &Item| {
            let named = i.description.as_deref().and_then(ticket_url);
            named.is_some_and(|url| url.eq_ignore_ascii_case(&ticket.url))
        };
        if doc.items.iter().any(same) {
            return Err(row_error(
                crate::delivery::github::ERR_ALREADY_IN_PLAN,
                "The ticket is part of the plan already.",
            ));
        }
        description = Some(with_ticket(description.as_deref().unwrap_or_default(), &ticket.url));
        issue_url = Some(ticket.url.clone());
    }
    let id = new_item_id(doc, kind);
    doc.items.push(Item {
        id: id.clone(),
        kind,
        name: fields.title.clone(),
        description,
        artifact_ids: None,
        parent_id: parent,
        task_id: None,
        footprint: None,
        due: None,
        release: fields.release.clone(),
        priority: fields.priority,
        hld: fields.hld.clone().filter(|h| !h.is_empty()),
    });
    Ok(RowResult { issue_number: Some(id.into()), issue_url, ..RowResult::default() })
}

/// MPR-FR-SNSC: the new milestone item of a `create_milestone` row.
fn create_milestone(doc: &mut FlowDocument, fields: &CreateMilestoneFields) -> RowResult {
    let id = new_item_id(doc, Kind::Milestone);
    doc.items.push(Item {
        id: id.clone(),
        kind: Kind::Milestone,
        name: fields.title.clone(),
        description: fields.description.clone().filter(|d| !d.is_empty()),
        artifact_ids: None,
        parent_id: None,
        task_id: None,
        footprint: None,
        due: fields.due.clone(),
        release: fields.release.clone(),
        priority: None,
        hld: None,
    });
    RowResult { milestone_number: Some(id.into()), ..RowResult::default() }
}

fn text(value: &Value) -> Result<Option<String>, RowError> {
    match value {
        Value::Null => Ok(None),
        Value::String(s) if s.is_empty() => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(invalid()),
    }
}

/// MPR-FR-NXRM, MPR-FR-MYEN: set each changed field of the item `number`. The
/// value before of each change is checked against the Flow first, so a refusal
/// changes nothing.
fn modify(
    doc: &mut FlowDocument,
    settings: &DeliverySettings,
    proposal: &MapPlanProposal,
    number: &PlanNumber,
    changes: &[RowChange],
) -> Result<Vec<String>, RowError> {
    let id = number.as_id().ok_or_else(invalid)?.to_string();
    let current = item(doc, &id).ok_or_else(not_found)?.clone();
    for change in changes {
        if field_value(doc, settings, &current, &change.field) != change.before {
            return Err(changed());
        }
    }
    let milestone_now = milestone_of(doc, &id).map(|m| m.id.clone());
    let mut next = current;
    let mut applied = Vec::with_capacity(changes.len());
    for change in changes {
        let after = &change.after;
        match change.field.as_str() {
            "title" => next.name = text(after)?.ok_or_else(invalid)?,
            "body" | "description" => {
                // MPR-FR-VIAQ: the item stays the plan item of its ticket.
                let url = next.description.as_deref().and_then(ticket_url).map(str::to_string);
                next.description = text(after)?;
                let new = next.description.as_deref().unwrap_or_default();
                if let Some(url) = url.filter(|_| ticket_url(new).is_none()) {
                    next.description = Some(with_ticket(new, &url));
                }
            }
            "type" => {
                let name = text(after)?.ok_or_else(invalid)?;
                next.kind = kind_of_type(settings, &name).ok_or_else(invalid)?;
            }
            // The milestone or the parent is the parent item. A removed parent
            // leaves the item in its milestone.
            "milestone" => next.parent_id = id_of(proposal, after, true)?,
            "parent" => {
                next.parent_id = match id_of(proposal, after, false)? {
                    Some(parent) => Some(parent),
                    None => milestone_now.clone(),
                }
            }
            "due" => next.due = text(after)?,
            "release" => next.release = text(after)?,
            "priority" => {
                next.priority = match text(after)? {
                    Some(p) => Some(Priority::parse(&p).ok_or_else(invalid)?),
                    None => None,
                }
            }
            "hld" => {
                let ids = after.as_array().ok_or_else(invalid)?;
                let ids: Vec<String> =
                    ids.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
                next.hld = (!ids.is_empty()).then_some(ids);
            }
            _ => return Err(invalid()),
        }
        applied.push(change.field.clone());
    }
    if let Some(slot) = doc.items.iter_mut().find(|i| i.id == id) {
        *slot = next;
    }
    Ok(applied)
}

/// MPR-FR-PKMR to MPR-FR-MYEN: apply the row at `at` to `doc`. The document is
/// changed only where the answer is `Ok`. The caller validates the result
/// (MPR-FR-BUTS).
pub fn apply_to_document(
    doc: &mut FlowDocument,
    settings: &DeliverySettings,
    proposal: &MapPlanProposal,
    at: usize,
) -> Result<RowResult, RowError> {
    let mut next = doc.clone();
    let result = match &proposal.rows[at].fields {
        RowFields::CreateIssue(fields) => create_issue(&mut next, settings, proposal, fields)?,
        RowFields::CreateMilestone(fields) => create_milestone(&mut next, fields),
        RowFields::ModifyIssue(ModifyIssueFields { number, changes, .. }) => {
            let applied = modify(&mut next, settings, proposal, number, changes)?;
            RowResult {
                issue_number: Some(number.clone()),
                applied_changes: Some(applied),
                ..RowResult::default()
            }
        }
        RowFields::ModifyMilestone(ModifyMilestoneFields { number, changes, .. }) => {
            let applied = modify(&mut next, settings, proposal, number, changes)?;
            RowResult {
                milestone_number: Some(number.clone()),
                applied_changes: Some(applied),
                ..RowResult::default()
            }
        }
        RowFields::NewTask(_) | RowFields::ModifyTask(_) | RowFields::DropTask(_) => {
            return Err(invalid())
        }
    };
    *doc = next;
    Ok(result)
}
