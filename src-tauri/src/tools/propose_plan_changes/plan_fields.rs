//! The plan fields of a row, `release`, `priority`, and `hld`
//! (`PPT-propose-plan-changes-tool.md` PPT-FR-CKTB), and the fields that a
//! Flow plan does not have (PPT-FR-DNJA). Every function here is pure.

use crate::factory::hld::links::{refs_of, PartRef, LINK_PREFIX};
use crate::factory::hld::HldIndex;
use serde_json::{json, Value};

use super::rows::{echo, invalid, OP_CREATE_MILESTONE, OP_MODIFY_MILESTONE, OP_TASK};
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

/// PPT-FR-CKTB: the **unknown HLD part** refusal.
pub fn unknown_hld(at: usize, name: &str) -> PlanRefusal {
    invalid(
        "unknown_hld_part",
        format!(
            "Row {at}: the HLD has no part with the name {}. Read `list_hld_parts` for the names.",
            echo(name)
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
/// the row names an HLD part.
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
    // A new task takes no release.
    if row.op == OP_TASK && row.release.is_some() {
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

/// PPT-FR-CKTB: the link entries that the row gives, trimmed and once each.
/// An entry of a changed issue names parts of the HLD, or parts that the issue
/// links already (`current`). A new issue can link a part that the turn adds to
/// the HLD (PPT-FR-JUWZ). `Some(empty)` removes the link.
pub fn hld_of(
    row: &PlanRowArg,
    at: usize,
    known: &HldIndex,
    current: &[String],
) -> Result<Option<Vec<String>>, PlanRefusal> {
    let Some(given) = &row.hld else { return Ok(None) };
    let linked: Vec<PartRef> = current.iter().flat_map(|e| refs_of(e)).collect();
    let mut entries: Vec<String> = Vec::new();
    for line in given.as_deref().unwrap_or(&[]).iter().flat_map(|e| e.lines()) {
        let entry = line.trim();
        let entry = entry.strip_prefix(LINK_PREFIX).unwrap_or(entry).trim();
        if entry.is_empty() || entries.iter().any(|x| x == entry) {
            continue;
        }
        if row.op != "create_issue" {
            let unknown = known.unknown_refs(&[entry.to_string()]);
            if let Some(part) = unknown.iter().find(|r| !linked.contains(r)) {
                return Err(unknown_hld(at, part.text()));
            }
        }
        entries.push(entry.to_string());
    }
    Ok(Some(entries))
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
