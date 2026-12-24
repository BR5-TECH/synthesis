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

/// MPR-FR-SNSC: a new item id: the prefix of the kind and the first number from
/// the count of the items of that kind, plus one, that no item holds.
pub fn new_item_id(doc: &FlowDocument, kind: Kind) -> String {
    let same = doc.items.iter().filter(|i| i.kind == kind).count();
    let mut n = same + 1;
    loop {
        let id = format!("{}{n}", prefix(kind));
        if !doc.items.iter().any(|i| i.id == id) && !doc.edges.iter().any(|e| e.id == id) {
            return id;
        }
        n += 1;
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

/// MPR-FR-GZSQ: the folder of the stories file of a new Flow feature,
/// relative to the project root.
pub const FEATURE_FILES: &str = "plan/features";

/// MPR-FR-GZSQ: a Markdown file that an accepted row writes beside the Flow
/// file. `path` is relative to the project root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowFile {
    pub path: String,
    pub body: String,
}

/// What an accepted row of a `file` source does: the result of the row, and
/// the Markdown file that it writes, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowRowOutcome {
    pub result: RowResult,
    pub file: Option<RowFile>,
}

/// MPR-FR-GZSQ: the first paragraph of `body`: its lines up to the first
/// blank line, with the blank lines before it removed.
pub fn first_paragraph(body: &str) -> String {
    let lines: Vec<&str> = body
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| !l.trim().is_empty())
        .collect();
    lines.join("\n").trim().to_string()
}

/// MPR-FR-GZSQ: a new feature with a body keeps the body in the file
/// `plan/features/<id>.md`. The file is its first artifact, and its
/// description is the first paragraph of the body.
fn feature_file(id: &str, body: Option<&str>) -> Option<RowFile> {
    let body = body.filter(|b| !b.trim().is_empty())?;
    let body = if body.ends_with('\n') { body.to_string() } else { format!("{body}\n") };
    Some(RowFile { path: format!("{FEATURE_FILES}/{id}.md"), body })
}

/// MPR-FR-PKMR, MPR-FR-GZSQ: the new item of a `create_issue` row, and the
/// stories file of a new feature.
fn create_issue(
    doc: &mut FlowDocument,
    settings: &DeliverySettings,
    proposal: &MapPlanProposal,
    fields: &CreateIssueFields,
) -> Result<FlowRowOutcome, RowError> {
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
    let id = new_item_id(doc, kind);
    let file = match kind {
        Kind::Feature => feature_file(&id, fields.body.as_deref()),
        _ => None,
    };
    let description = match &file {
        Some(file) => Some(first_paragraph(&file.body)),
        None => fields.body.clone(),
    };
    doc.items.push(Item {
        id: id.clone(),
        kind,
        name: fields.title.clone(),
        description: description.filter(|b| !b.is_empty()),
        artifact_ids: file.as_ref().map(|f| vec![f.path.clone()]),
        parent_id: parent,
        draft_id: None,
        footprint: None,
        due: None,
        release: fields.release.clone(),
        priority: fields.priority,
        hld: fields.hld.clone().filter(|h| !h.is_empty()),
    });
    let result = RowResult { issue_number: Some(id.into()), ..RowResult::default() };
    Ok(FlowRowOutcome { result, file })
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
        draft_id: None,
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
            "body" | "description" => next.description = text(after)?,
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
/// (MPR-FR-BUTS) and writes the file of the outcome (MPR-FR-GZSQ).
pub fn apply_to_document(
    doc: &mut FlowDocument,
    settings: &DeliverySettings,
    proposal: &MapPlanProposal,
    at: usize,
) -> Result<FlowRowOutcome, RowError> {
    let mut next = doc.clone();
    let done = |result| FlowRowOutcome { result, file: None };
    let outcome = match &proposal.rows[at].fields {
        RowFields::CreateIssue(fields) => create_issue(&mut next, settings, proposal, fields)?,
        RowFields::CreateMilestone(fields) => done(create_milestone(&mut next, fields)),
        RowFields::ModifyIssue(ModifyIssueFields { number, changes, .. }) => {
            let applied = modify(&mut next, settings, proposal, number, changes)?;
            done(RowResult {
                issue_number: Some(number.clone()),
                applied_changes: Some(applied),
                ..RowResult::default()
            })
        }
        RowFields::ModifyMilestone(ModifyMilestoneFields { number, changes, .. }) => {
            let applied = modify(&mut next, settings, proposal, number, changes)?;
            done(RowResult {
                milestone_number: Some(number.clone()),
                applied_changes: Some(applied),
                ..RowResult::default()
            })
        }
        RowFields::NewDraft(_) | RowFields::ModifyDraft(_) | RowFields::DropDraft(_) => {
            return Err(invalid())
        }
    };
    *doc = next;
    Ok(outcome)
}
