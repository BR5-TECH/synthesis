//! The rows of `propose_plan_changes` that shape the change requests of a
//! feature (`PPT-propose-plan-changes-tool.md` PPT-FR-QCTM to PPT-FR-WSPA): a
//! new change, a change to a change request that has no task yet, and the drop
//! of one. Every function here is pure.

use std::collections::HashSet;

use rig::tool::ToolErrorKind;
use serde_json::json;

use super::basis::{Basis, Plan};
use super::rows::{
    bad_rows, echo, given, invalid, not_a_plan_issue, Needs, BLANK_BODY, BLANK_NAME, OP_CREATE,
    OP_DRAFT, OP_DROP_CHANGE, OP_MODIFY_CHANGE,
};
use super::PlanRowArg;
use crate::delivery::settings::{IssueKind, TypeMapping};
use crate::diagram_source::{broken_lines, new_broken_diagrams};
use crate::map_plan::{
    ChangeItem, DropDraftFields, ItemArg, ModifyDraftFields, NewDraftFields, OrderRef, ParentRef,
    RowChange, RowFields,
};
use crate::tools::plan_refusals::PlanRefusal;

/// PPT-FR-PGIA: an unpublished change request with no task, as the Factory
/// state and its draft hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenChange {
    pub item: ChangeItem,
    pub name: String,
    pub body: String,
    /// The stored order, with a name for each id.
    pub after: Vec<OrderRef>,
}

/// Whether the `op` is one of a change row.
pub fn is_change_op(op: &str) -> bool {
    matches!(op, OP_DRAFT | OP_MODIFY_CHANGE | OP_DROP_CHANGE)
}

fn not_open(at: usize, id: &str) -> PlanRefusal {
    PlanRefusal::new(
        ToolErrorKind::NotFound,
        "not_an_open_change_request",
        true,
        format!(
            "Row {at}: the id {} names no change request that waits for its task. Read the ids in your input or with `read_factory_state`.",
            echo(id)
        ),
    )
}

fn bad_order(at: usize) -> PlanRefusal {
    invalid(
        "bad_order",
        format!("Row {at}: `after` names the `key` of another change row, a change request that waits for its task, or a task or a defect of the plan."),
    )
}

/// PPT-FR-XVUJ: a second change row of a defect, or one with an order.
fn one_for_a_defect(at: usize) -> PlanRefusal {
    invalid(
        "one_change_for_a_defect",
        format!("Row {at}: a new defect takes one `new_change` row, with no `after`. Put all of the fix in that one change. Propose the order of the defect with a queue change after the author accepted it."),
    )
}

/// PPT-FR-WFCQ: the row that a new change names makes no feature and no defect.
fn not_a_package_row(at: usize) -> PlanRefusal {
    invalid(
        "bad_parent_row",
        format!("`parent_row` of row {at} must name an earlier `create_issue` row whose Type is a feature or a defect."),
    )
}

/// PPT-FR-IOEE: the refusal of a bare ticket for a task of a feature.
fn needs_change_request(at: usize) -> PlanRefusal {
    invalid(
        "task_needs_change_request",
        format!("Row {at}: a task of a feature starts as a change request. Send a `new_change` row that names the feature in `parent_issue`, or in `parent_row` where the same call makes the feature. Use `ticket_only` only when the author asked for a ticket with no change request."),
    )
}

/// PPT-FR-CAGU: refuse a prompt with a broken diagram that `known`, the prompt
/// as it stands, does not hold. The message is one line, because a **rows
/// refused** refusal lists one line for each row (PPT-FR-ELJI).
fn check_diagrams(body: &str, known: &str, at: usize) -> Result<(), PlanRefusal> {
    let broken = new_broken_diagrams(body, &[known]);
    if broken.is_empty() {
        return Ok(());
    }
    let lines = broken_lines(&broken);
    let lines: Vec<&str> = lines.lines().map(str::trim).collect();
    Err(invalid(
        "broken_diagram",
        format!(
            "Row {at}: a diagram in `body` does not draw. {} Correct it, or leave it out, and call again.",
            lines.join(" ")
        ),
    ))
}

/// PPT-FR-GEYG: two rows of a proposal name the same change.
pub fn names_a_change_twice<'a>(changes: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    changes.map(str::trim).any(|id| !seen.insert(id))
}

/// PPT-FR-QCTM, PPT-FR-PGIA, PPT-FR-UTGK: what the arguments of a change row
/// alone decide.
pub fn check_shape(row: &PlanRowArg, at: usize, needs: &mut Needs) -> Result<(), PlanRefusal> {
    needs.change_items |= row.after.as_ref().is_some_and(|a| !a.is_empty());
    if row.op == OP_DRAFT {
        if given(&row.name).is_none() {
            return Err(invalid("blank_name", BLANK_NAME));
        }
        if given(&row.body).is_none() {
            return Err(invalid("blank_body", BLANK_BODY));
        }
        check_diagrams(row.body.as_deref().unwrap_or_default(), "", at)?;
        needs.change_items |= matches!(row.parent_issue, Some(Some(_)));
        return Ok(());
    }
    needs.change_items = true;
    if given(&row.change).is_none() {
        return Err(not_open(at, ""));
    }
    if row.op == OP_MODIFY_CHANGE {
        if row.name.is_some() && given(&row.name).is_none() {
            return Err(invalid("blank_name", BLANK_NAME));
        }
        if row.body.is_some() && given(&row.body).is_none() {
            return Err(invalid("blank_body", BLANK_BODY));
        }
    }
    Ok(())
}

/// The fields of a change row, checked against the facts.
pub fn build(row: &PlanRowArg, at: usize, basis: &Basis) -> Result<RowFields, PlanRefusal> {
    match row.op.as_str() {
        OP_MODIFY_CHANGE => modify(row, at, basis).map(RowFields::ModifyDraft),
        OP_DROP_CHANGE => {
            let (id, open) = open_change(row, at, basis)?;
            Ok(RowFields::DropDraft(DropDraftFields {
                draft_id: id,
                name: open.name.clone(),
                item: open.item.clone(),
            }))
        }
        _ => new_change(row, at, basis).map(RowFields::NewDraft),
    }
}

/// PPT-FR-QCTM, PPT-FR-JCPZ, PPT-FR-WFCQ: a new change, with the plan item, or
/// the row of a new feature, that it is a
/// change request of. A row that names none takes the feature of the
/// discussion (PPT-FR-NSTR, MPR-FR-HNNV).
fn new_change(row: &PlanRowArg, at: usize, basis: &Basis) -> Result<NewDraftFields, PlanRefusal> {
    let parent_row = given(&row.parent_row).map(str::to_string);
    if let Some(key) = &parent_row {
        let made = basis.create_types.get(key).map(|name| kind_of(basis, name.as_deref()));
        match made.flatten() {
            Some(IssueKind::Feature) => {}
            Some(IssueKind::Defect) => {
                let first = basis.first_changes.get(key).map(String::as_str);
                let ordered = row.after.as_ref().is_some_and(|a| !a.is_empty());
                if ordered || first != Some(row.key.trim()) {
                    return Err(one_for_a_defect(at));
                }
            }
            _ => return Err(not_a_package_row(at)),
        }
    }
    let item = match &row.parent_issue {
        _ if parent_row.is_some() => None,
        Some(Some(named)) => Some(change_item(named, at, basis)?),
        _ => basis
            .subject
            .as_ref()
            .and_then(|id| basis.change_items.get(id))
            .filter(|target| target.open)
            .map(|target| target.item.clone()),
    };
    Ok(NewDraftFields {
        name: given(&row.name).unwrap_or_default().to_string(),
        body: row.body.clone().unwrap_or_default(),
        item,
        parent_row,
        after: order_of(row, at, basis)?.unwrap_or_default(),
    })
}

/// The id of a plan item that the model named, and whether the plan holds it.
/// GDP-FR-NFWA: the Factory state shows the agent the item id of a GitHub issue,
/// so the id itself is read too.
fn item_id(named: &ItemArg, basis: &Basis) -> (String, bool) {
    match &basis.plan {
        Plan::Github(facts) => {
            let text = named.as_id();
            let number = text.strip_prefix("issue-").unwrap_or(&text).parse::<u64>().ok();
            let in_plan = number.is_some_and(|n| facts.plan_numbers.contains(&n));
            (number.map(|n| format!("issue-{n}")).unwrap_or(text), in_plan)
        }
        Plan::Flow(doc) => {
            let id = named.as_id();
            let in_plan = doc.items.iter().any(|i| i.id == id);
            (id, in_plan)
        }
    }
}

fn change_item(named: &ItemArg, at: usize, basis: &Basis) -> Result<ChangeItem, PlanRefusal> {
    let (id, in_plan) = item_id(named, basis);
    match basis.change_items.get(&id) {
        Some(target) if target.open => Ok(target.item.clone()),
        None if !in_plan => Err(not_a_plan_issue(named)),
        _ => Err(invalid(
            "no_change_request_here",
            format!("Row {at}: a new change belongs to a feature, or to a task or a defect that has no change request yet. Name such an item in `parent_issue`, or leave it out."),
        )),
    }
}

fn open_change<'a>(
    row: &PlanRowArg,
    at: usize,
    basis: &'a Basis,
) -> Result<(String, &'a OpenChange), PlanRefusal> {
    let id = given(&row.change).unwrap_or_default();
    let open = basis.open_changes.get(id).ok_or_else(|| not_open(at, id))?;
    Ok((id.to_string(), open))
}

/// PPT-FR-WSPA: the order of a row, or `None` where the row gives none.
fn order_of(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
) -> Result<Option<Vec<OrderRef>>, PlanRefusal> {
    let Some(after) = &row.after else { return Ok(None) };
    let mut out: Vec<OrderRef> = Vec::with_capacity(after.len());
    for named in after {
        let text = named.as_id();
        let found = if basis.change_keys.contains(&text) {
            (text != row.key.trim()).then_some(OrderRef::Row { row: text })
        } else if let Some(open) = basis.open_changes.get(&text) {
            (given(&row.change) != Some(text.as_str()))
                .then(|| OrderRef::Draft { name: open.name.clone(), draft: text })
        } else {
            let (id, _) = item_id(named, basis);
            basis
                .change_items
                .get(&id)
                .filter(|t| t.item.kind.as_deref() != Some("feature"))
                .map(|t| OrderRef::Item { name: t.item.name.clone(), item: id })
        };
        let found = found.ok_or_else(|| bad_order(at))?;
        if !out.contains(&found) {
            out.push(found);
        }
    }
    Ok(Some(out))
}

/// PPT-FR-PGIA: the changed fields of a change request, with the values before.
fn modify(row: &PlanRowArg, at: usize, basis: &Basis) -> Result<ModifyDraftFields, PlanRefusal> {
    let (draft_id, open) = open_change(row, at, basis)?;
    let change = |field: &str, before, after| RowChange {
        field: field.to_string(),
        before,
        after,
        added: None,
        removed: None,
        reason: None,
    };
    let mut changes = Vec::new();
    if let Some(name) = given(&row.name).filter(|n| *n != open.name) {
        changes.push(change("name", json!(open.name), json!(name)));
    }
    if let Some(body) = row.body.as_ref().filter(|b| **b != open.body) {
        check_diagrams(body, &open.body, at)?;
        changes.push(change("body", json!(open.body), json!(body)));
    }
    if let Some(after) = order_of(row, at, basis)?.filter(|a| *a != open.after) {
        changes.push(change("after", json!(open.after), json!(after)));
    }
    if changes.is_empty() {
        return Err(invalid(
            "no_change",
            format!("Row {at} changes nothing in the change request as it stands."),
        ));
    }
    Ok(ModifyDraftFields { draft_id, name: open.name.clone(), item: open.item.clone(), changes })
}

/// PPT-FR-IOEE: refuse a new ticket for a task whose parent is a feature, unless
/// the row says that the author asked for a ticket alone. A row that says no
/// kind is a ticket too. An excluded Type is not part of the plan, so it passes.
pub fn check_ticket(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    issue_type: Option<&str>,
    parent: Option<&ParentRef>,
) -> Result<(), PlanRefusal> {
    let ticket = matches!(kind_of(basis, issue_type), None | Some(IssueKind::Task))
        && basis.settings.map_type(issue_type) != TypeMapping::Excluded;
    if row.ticket_only == Some(true) || !ticket {
        return Ok(());
    }
    let under_feature = match parent {
        Some(ParentRef::Issue(number)) => {
            let id = match number.as_u64() {
                Some(n) => format!("issue-{n}"),
                None => number.as_id().unwrap_or_default().to_string(),
            };
            basis.change_items.get(&id).is_some_and(|t| t.item.kind.as_deref() == Some("feature"))
        }
        Some(ParentRef::Row(key)) => basis
            .create_types
            .get(key)
            .is_some_and(|name| kind_of(basis, name.as_deref()) == Some(IssueKind::Feature)),
        None => false,
    };
    if under_feature {
        return Err(needs_change_request(at));
    }
    Ok(())
}

/// DSR-FR-MKIG: the kind of a Type. A Flow row with no Type is a task where the
/// untyped choice is unset (MPR-FR-PNOV).
fn kind_of(basis: &Basis, issue_type: Option<&str>) -> Option<IssueKind> {
    match basis.settings.map_type(issue_type) {
        TypeMapping::Kind(kind) => Some(kind),
        _ if issue_type.is_none() && matches!(basis.plan, Plan::Flow(_)) => Some(IssueKind::Task),
        _ => None,
    }
}

/// What a row says to the other rows of its proposal.
pub struct RowFacts<'a> {
    pub key: &'a str,
    pub op: &'a str,
    pub issue_type: Option<&'a str>,
    /// The row that a new change names as its item.
    pub parent_row: Option<&'a str>,
}

/// What the rows of a proposal say about each other: the keys of the new and
/// the changed change rows, which `after` can name, the Type of each
/// `create_issue` row, which tells what it makes, and the first new change of
/// each one.
pub fn note_row(row: &RowFacts<'_>, needs: &mut Needs) {
    let key = row.key.trim().to_string();
    if matches!(row.op, OP_DRAFT | OP_MODIFY_CHANGE) {
        needs.change_keys.insert(key.clone());
    }
    if let (OP_DRAFT, Some(parent)) = (row.op, row.parent_row) {
        needs.first_changes.entry(parent.trim().to_string()).or_insert_with(|| key.clone());
    }
    if row.op == OP_CREATE {
        needs.create_types.insert(key, row.issue_type.map(|t| t.trim().to_string()));
    }
}

/// PPT-FR-GEYG: the refusal of a change that two rows name.
pub fn named_twice() -> PlanRefusal {
    bad_rows()
}
