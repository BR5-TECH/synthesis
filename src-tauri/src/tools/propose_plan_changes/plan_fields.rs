//! The plan fields of a row, `release`, `priority`, and `hld`
//! (`PPT-propose-plan-changes-tool.md` PPT-FR-CKTB), and the fields that a
//! Flow plan does not have (PPT-FR-DNJA). Every function here is pure.

use std::collections::HashSet;

use serde_json::{json, Value};

use super::rows::{echo, invalid, OP_CREATE_MILESTONE, OP_DRAFT, OP_MODIFY_MILESTONE};
use super::PlanRowArg;
use crate::flow_validation::model::Priority;
use crate::map_plan::RowChange;
use crate::tools::plan_refusals::PlanRefusal;

// PPT contract surface, "Refusals".
pub const BAD_PRIORITY: &str = "`priority` is `high`, `normal`, or `low`.";

/// PPT-FR-DNJA: the **not in a Flow plan** refusal.
pub fn not_in_flow(at: usize) -> PlanRefusal {
    invalid(
        "not_in_flow_plan",
        format!(
            "Row {at}: a Flow plan has no labels, no Status, no close, and no milestone state. Leave these fields out."
        ),
    )
}

/// PPT-FR-CKTB: the **bad priority** refusal.
pub fn bad_priority() -> PlanRefusal {
    invalid("bad_priority", BAD_PRIORITY)
}

/// PPT-FR-CKTB: the **unknown HLD feature** refusal.
pub fn unknown_hld(at: usize, id: &str) -> PlanRefusal {
    invalid(
        "unknown_hld_feature",
        format!(
            "Row {at}: the HLD has no feature with the id {}. Use the ids of the HLD, or the next free id of a capability for a feature that you add to the HLD in this turn.",
            echo(id)
        ),
    )
}

/// PPT-FR-CKTB: the **release not allowed** refusal.
pub fn release_not_allowed(at: usize) -> PlanRefusal {
    invalid("release_not_allowed", format!("Row {at}: only a milestone or a defect has a release."))
}

/// PPT-FR-DNJA: whether a row gives a field that a Flow plan does not have.
pub fn has_github_only_field(row: &PlanRowArg) -> bool {
    row.labels.is_some()
        || row.labels_add.is_some()
        || row.labels_remove.is_some()
        || row.status.is_some()
        || row.close_reason.is_some()
        || row.state.is_some()
}

/// PPT-FR-CKTB, PPT-FR-DNJA: the checks of the plan fields that the arguments
/// alone decide. `flow` is true for a `file` source. `needs_hld` is set where
/// the row names an HLD feature.
pub fn check_shape(
    row: &PlanRowArg,
    at: usize,
    flow: bool,
    needs_hld: &mut bool,
) -> Result<(), PlanRefusal> {
    if flow && has_github_only_field(row) {
        return Err(not_in_flow(at));
    }
    if let Some(Some(priority)) = &row.priority {
        if Priority::parse(priority.trim()).is_none() {
            return Err(bad_priority());
        }
    }
    // A new change takes no release.
    if row.op == OP_DRAFT && row.release.is_some() {
        return Err(release_not_allowed(at));
    }
    if matches!(&row.hld, Some(Some(ids)) if !ids.is_empty()) {
        *needs_hld = true;
    }
    Ok(())
}

/// Whether the row is a milestone row, which takes a release.
pub fn is_milestone_op(op: &str) -> bool {
    op == OP_CREATE_MILESTONE || op == OP_MODIFY_MILESTONE
}

/// PPT-FR-CKTB: the release that the row gives: `None` where it gives none,
/// `Some(None)` where it removes it. A release on a row that is not a defect
/// is refused. `defect` tells whether the issue is a defect after the row.
pub fn release_of(
    row: &PlanRowArg,
    at: usize,
    defect: bool,
) -> Result<Option<Option<String>>, PlanRefusal> {
    let Some(release) = &row.release else { return Ok(None) };
    if !defect && !is_milestone_op(&row.op) {
        return Err(release_not_allowed(at));
    }
    Ok(Some(release.as_deref().map(str::trim).filter(|r| !r.is_empty()).map(str::to_string)))
}

/// PPT-FR-CKTB: the priority that the row gives. `null` is `normal`.
pub fn priority_of(row: &PlanRowArg) -> Result<Option<Priority>, PlanRefusal> {
    match &row.priority {
        None => Ok(None),
        Some(None) => Ok(Some(Priority::Normal)),
        Some(Some(p)) => Priority::parse(p.trim()).map(Some).ok_or_else(bad_priority),
    }
}

/// PPT-FR-JUWZ: whether `id` can be the one of a feature that the same turn adds
/// to the HLD: the next numbers of a capability, or the first one of a new one.
fn is_new_id(id: &str, known: &HashSet<String>) -> bool {
    let split = |id: &str| {
        let (prefix, number) = id.rsplit_once('-')?;
        Some((prefix.to_string(), number.parse::<u64>().ok()?))
    };
    let Some((prefix, number)) = split(id) else { return false };
    let highest =
        known.iter().filter_map(|k| split(k)).filter(|k| k.0 == prefix).map(|k| k.1).max();
    // A capability of the HLD keeps its own form of an ID, for example `F-AUTH-3`.
    if let Some(highest) = highest {
        return number > highest;
    }
    number == 1
        && prefix.starts_with(|c: char| c.is_ascii_uppercase())
        && prefix.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// PPT-FR-CKTB: the HLD ids that the row gives, trimmed and once each, each one
/// a feature of the HLD. A new issue can cite a feature that the turn adds to
/// the HLD. `Some(empty)` removes them.
pub fn hld_of(
    row: &PlanRowArg,
    at: usize,
    known: &HashSet<String>,
) -> Result<Option<Vec<String>>, PlanRefusal> {
    let Some(given) = &row.hld else { return Ok(None) };
    let mut ids: Vec<String> = Vec::new();
    for id in given.as_deref().unwrap_or(&[]) {
        let id = id.trim();
        if id.is_empty() || ids.iter().any(|x| x == id) {
            continue;
        }
        let new = row.op == "create_issue" && is_new_id(id, known);
        if !known.contains(id) && !new {
            return Err(unknown_hld(at, id));
        }
        ids.push(id.to_string());
    }
    Ok(Some(ids))
}

fn change(field: &str, before: Value, after: Value) -> RowChange {
    RowChange { field: field.to_string(), before, after, added: None, removed: None, reason: None }
}

/// MPR-FR-ZSCK: the changes of the plan fields of a changed issue, where each
/// differs from the value before. `before` reads the value of a field.
pub fn field_changes(
    release: Option<Option<String>>,
    priority: Option<Priority>,
    hld: Option<Vec<String>>,
    before: impl Fn(&str) -> Value,
) -> Vec<RowChange> {
    let mut changes = Vec::new();
    if let Some(release) = release {
        let after = json!(release);
        let was = before("release");
        if was != after {
            changes.push(change("release", was, after));
        }
    }
    if let Some(priority) = priority {
        let after = json!(priority.as_str());
        let was = before("priority");
        // An absent priority is `normal` (FGV-FR-HBTA).
        let same = was == after || (was.is_null() && priority == Priority::Normal);
        if !same {
            changes.push(change("priority", was, after));
        }
    }
    if let Some(hld) = hld {
        let after = json!(hld);
        let was = before("hld");
        let was_list = if was.is_null() { json!([]) } else { was.clone() };
        if was_list != after {
            changes.push(change("hld", was, after));
        }
    }
    changes
}
