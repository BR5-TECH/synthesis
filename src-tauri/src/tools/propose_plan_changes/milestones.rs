//! The milestone rows of `propose_plan_changes`: `create_milestone` and
//! `modify_milestone` (`PPT-propose-plan-changes-tool.md` PPT-FR-MCRT to
//! PPT-FR-MROW).
//!
//! The same two steps as the issue rows, both pure. [`check_milestone_row`]
//! checks what the arguments alone show. [`build_create_milestone`] and
//! [`build_modify_milestone`] check the row against the facts of the plan. A
//! refusal names a number, a title, or a state that the model gave, and
//! numbers of issues of the plan. It holds no other text of the model.

use std::collections::HashSet;

use rig::tool::ToolErrorKind;
use serde_json::{json, Value};

use super::rows::{bad_rows, echo, given, invalid, waiting, Earlier, Needs, OP_CREATE_MILESTONE};
use super::PlanRowArg;
use crate::delivery::github::plan_reads::{MilestoneFact, PlanFacts};
use crate::map_plan::{
    CreateMilestoneFields, MapPlanRow, ModifyMilestoneFields, RowChange, RowFields,
};
use crate::tools::plan_refusals::PlanRefusal;

// PPT contract surface, "Refusals".
pub const BAD_DUE: &str = "`due` is a date in the form YYYY-MM-DD.";
pub const BAD_STATE: &str = "`state` of a milestone is `open` or `closed`.";

/// How many numbers of open issues a refusal names.
const NAMED_ISSUES: usize = 20;

/// PPT-FR-MCRT: whether `due` is a calendar date in the form `YYYY-MM-DD`.
pub fn valid_due(due: &str) -> bool {
    let bytes = due.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes.iter().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let number = |from: usize, to: usize| due[from..to].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year > 0 && (1..=last).contains(&day)
}

/// The form of a title for a comparison: without case and without the space at
/// either end (PPT-FR-MCRT).
pub fn normal(title: &str) -> String {
    title.trim().to_lowercase()
}

pub fn title_taken(title: &str) -> PlanRefusal {
    invalid(
        "milestone_title_taken",
        format!(
            "Another milestone already has the title {}. GitHub refuses a duplicate title. Use another title.",
            echo(title)
        ),
    )
}

pub fn not_a_milestone(number: i64) -> PlanRefusal {
    PlanRefusal::new(
        ToolErrorKind::NotFound,
        "not_a_milestone",
        true,
        format!("Milestone number {number} is not a milestone of the repository."),
    )
}

/// PPT-FR-DNJA: the **not a milestone** refusal for a Flow item id.
pub fn not_a_milestone_id(id: &str) -> PlanRefusal {
    PlanRefusal::new(
        ToolErrorKind::NotFound,
        "not_a_milestone",
        true,
        format!("Milestone {} is not a milestone of the plan.", echo(id)),
    )
}

fn no_change(at: usize, number: u64) -> PlanRefusal {
    invalid("no_change", format!("Row {at} changes nothing in milestone {number} as it stands."))
}

fn has_open_issues(at: usize, number: u64, open: &[u64]) -> PlanRefusal {
    let mut named: Vec<String> = open.iter().take(NAMED_ISSUES).map(|n| format!("#{n}")).collect();
    if open.len() > NAMED_ISSUES {
        named.push(format!("and {} more", open.len() - NAMED_ISSUES));
    }
    invalid(
        "milestone_has_open_issues",
        format!(
            "Row {at}: milestone {number} has open plan issues: {}. A milestone with open issues cannot be closed. Tell the author, or add rows that close those issues.",
            named.join(", ")
        ),
    )
}

/// PPT-FR-MCRT, PPT-FR-MMOD: the checks of a milestone row that the arguments
/// alone decide. `earlier` holds the titles that the rows before it use.
pub fn check_milestone_row(
    op: &str,
    row: &PlanRowArg,
    earlier: &mut Earlier<'_>,
    needs: &mut Needs,
) -> Result<(), PlanRefusal> {
    let create = op == OP_CREATE_MILESTONE;
    if row.title.is_some() && given(&row.title).is_none() {
        return Err(invalid("blank_title", super::rows::BLANK_TITLE));
    }
    if create && given(&row.title).is_none() {
        return Err(invalid("blank_title", super::rows::BLANK_TITLE));
    }
    if let Some(Some(due)) = &row.due {
        if !valid_due(due.trim()) {
            return Err(invalid("bad_due", BAD_DUE));
        }
    }
    if !create {
        if row.number.is_none() || (!earlier.flow && row.number_i64().is_none()) {
            return Err(bad_rows());
        }
        if let Some(state) = &row.state {
            if !["open", "closed"].contains(&state.trim()) {
                return Err(invalid("bad_state", BAD_STATE));
            }
        }
    }
    needs.milestones = true;
    // PPT-FR-MCRT, PPT-FR-UYZS: a title that another row of the call has. The
    // rule is of a GitHub source alone.
    if let Some(title) = given(&row.title).filter(|_| !earlier.flow) {
        if !earlier.titles.insert(normal(title)) {
            return Err(title_taken(title));
        }
    }
    Ok(())
}

/// PPT-FR-MCRT: a new milestone, checked against the milestones of the
/// repository.
pub fn build_create_milestone(
    row: &PlanRowArg,
    at: usize,
    facts: &PlanFacts,
) -> Result<MapPlanRow, PlanRefusal> {
    let title = given(&row.title).unwrap_or_default().to_string();
    let all = facts.repo_milestones.as_deref().unwrap_or(&[]);
    if all.iter().any(|m| normal(&m.title) == normal(&title)) {
        return Err(title_taken(&title));
    }
    Ok(waiting(
        &row.key,
        RowFields::CreateMilestone(CreateMilestoneFields {
            title,
            description: row.description.clone().filter(|d| !d.trim().is_empty()),
            due: row.due.clone().flatten().map(|d| d.trim().to_string()),
            // PPT-FR-CKTB: a milestone takes a release.
            release: super::plan_fields::release_of(row, at, true)?.flatten(),
        }),
    ))
}

fn change(field: &str, before: Value, after: Value) -> RowChange {
    RowChange { field: field.to_string(), before, after, added: None, removed: None, reason: None }
}

/// PPT-FR-MMOD to PPT-FR-MRPN: a change to a milestone, with the value before
/// and the value after of each changed field. A field that does not change is
/// not part of the row. `closing` holds the plan issues that a row of the same
/// proposal closes (PPT-FR-MCLR).
pub fn build_modify_milestone(
    row: &PlanRowArg,
    at: usize,
    facts: &PlanFacts,
    closing: &HashSet<u64>,
) -> Result<MapPlanRow, PlanRefusal> {
    let wanted = row.number_i64().unwrap_or_default();
    let all = facts.repo_milestones.as_deref().unwrap_or(&[]);
    let m: &MilestoneFact = u64::try_from(wanted)
        .ok()
        .and_then(|n| all.iter().find(|m| m.number == n))
        .ok_or_else(|| not_a_milestone(wanted))?;
    let mut changes: Vec<RowChange> = Vec::new();
    if let Some(title) = given(&row.title).filter(|t| *t != m.title) {
        if all.iter().any(|o| o.number != m.number && normal(&o.title) == normal(title)) {
            return Err(title_taken(title));
        }
        changes.push(change("title", json!(m.title), json!(title)));
    }
    if let Some(description) = row.description.as_ref().filter(|d| **d != m.description) {
        changes.push(change("description", json!(m.description), json!(description)));
    }
    match &row.due {
        Some(Some(due)) if m.due.as_deref() != Some(due.trim()) => {
            changes.push(change("due", json!(m.due), json!(due.trim())));
        }
        Some(None) if m.due.is_some() => changes.push(change("due", json!(m.due), Value::Null)),
        _ => {}
    }
    let still_open: Vec<u64> =
        m.open_issues.iter().copied().filter(|n| !closing.contains(n)).collect();
    if let Some(state) = row.state.as_deref().map(str::trim).filter(|s| *s != m.state) {
        // PPT-FR-MCLR: a close needs every plan issue of the milestone closed.
        if state == "closed" && !still_open.is_empty() {
            return Err(has_open_issues(at, m.number, &still_open));
        }
        changes.push(change("state", json!(m.state), json!(state)));
    }
    // MPR-FR-ZSCK, GDP-FR-PHUU: the release line of the milestone.
    let release = super::plan_fields::release_of(row, at, true)?;
    let (_, release_now) = crate::delivery::github::plan_fields::split_release(&m.description);
    changes.extend(super::plan_fields::field_changes(release, None, None, |_| json!(release_now)));
    if changes.is_empty() {
        return Err(no_change(at, m.number));
    }
    let closed_now = (m.open_issues.len() - still_open.len()) as u64;
    Ok(waiting(
        &row.key,
        RowFields::ModifyMilestone(ModifyMilestoneFields {
            number: m.number.into(),
            title: m.title.clone(),
            base_updated_at: m.updated_at.clone(),
            open_issues: still_open.len() as u64,
            closed_issues: m.closed_issues + closed_now,
            changes,
        }),
    ))
}
