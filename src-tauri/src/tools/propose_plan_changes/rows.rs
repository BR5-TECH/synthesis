//! The rows of `propose_plan_changes`: their checks and their building
//! (`PPT-propose-plan-changes-tool.md` PPT-FR-PMQL to PPT-FR-QCTM).
//!
//! Two steps, both pure. [`check_shape`] checks what the arguments alone show
//! and says what the plan must be asked. [`build_rows`] checks the rows against
//! the facts of the plan and makes the rows of the proposal. A refusal names a
//! row by its place in the call, counted from 1, and a number, a label, a
//! Type, a milestone, or a Status that the model gave. It holds no other text
//! of the model.

use std::collections::{HashMap, HashSet};

use rig::tool::ToolErrorKind;
use serde_json::{json, Value};

use super::basis::{Basis, Plan};
use super::{changes, milestones, plan_fields, tickets};
use super::{PlanRowArg, MAX_LINK_ROWS, MAX_ROWS};
use crate::delivery::github::plan_fields::{issue_priority, label_release, split_hld};
use crate::delivery::github::plan_reads::{PlanFacts, PlanIssueDetail};
use crate::delivery::settings::{IssueKind, TypeMapping};
use crate::map_plan::{
    CreateIssueFields, MapPlanRow, MilestoneRef, ModifyIssueFields, ParentRef, RowChange,
    RowFields, RowState,
};
use crate::tools::bounded_argument;
use crate::tools::plan_refusals::PlanRefusal;

pub const OP_CREATE: &str = "create_issue";
pub const OP_MODIFY: &str = "modify_issue";
/// PPT-FR-MCRT, PPT-FR-MMOD: the two milestone ops.
pub const OP_CREATE_MILESTONE: &str = "create_milestone";
pub const OP_MODIFY_MILESTONE: &str = "modify_milestone";
/// Every `op` that a row can have.
pub const OPS: [&str; 7] = [
    OP_CREATE,
    OP_MODIFY,
    OP_CREATE_MILESTONE,
    OP_MODIFY_MILESTONE,
    OP_TASK,
    OP_MODIFY_TASK,
    OP_DROP_TASK,
];
/// PPT-FR-PGIA, PPT-FR-UTGK: the rework of a task that is not in the plan.
pub const OP_MODIFY_TASK: &str = "modify_task";
pub const OP_DROP_TASK: &str = "drop_task";
/// PVC-FR-RWDM: the `op` a model sends for a new task. The stored row kind keeps
/// its stored name (PVC-FR-ODXM).
pub const OP_TASK: &str = "new_task";
/// PVC-FR-SQAF: the earlier spellings of an `op`, still accepted and absent
/// from the schema, with the current one.
pub const OP_ALIASES: [(&str, &str); 4] = [
    ("new_change", OP_TASK),
    ("new_draft", OP_TASK),
    ("modify_change", OP_MODIFY_TASK),
    ("drop_change", OP_DROP_TASK),
];

// PPT contract surface, "Refusals".
pub const BAD_ROWS: &str = "Give 1 to 20 rows, each with its own `key` and an `op`, and no label in both `labels_add` and `labels_remove`.";
pub const BLANK_TITLE: &str = "Give the row a title.";
pub const BLANK_NAME: &str = "Give the new task a name.";
pub const BLANK_BODY: &str = "Give the full text of the new task in `body`.";
pub const BAD_CLOSE_REASON: &str = "`close_reason` is `completed` or `not_planned`.";

/// The longest name of the model that a refusal repeats, in characters.
const ECHO_CHARS: usize = 100;

pub fn echo(name: &str) -> String {
    bounded_argument(name.trim(), ECHO_CHARS)
}

pub fn invalid(code: &'static str, message: impl Into<String>) -> PlanRefusal {
    PlanRefusal::invalid(code, message)
}

pub fn bad_rows() -> PlanRefusal {
    invalid("bad_rows", BAD_ROWS)
}

pub(super) fn not_a_plan_issue(number: impl std::fmt::Display) -> PlanRefusal {
    PlanRefusal::new(
        ToolErrorKind::NotFound,
        "not_a_plan_issue",
        true,
        format!("Issue number {number} is not part of the delivery plan."),
    )
}

pub(super) fn no_change(at: usize, number: impl std::fmt::Display) -> PlanRefusal {
    invalid("no_change", format!("Row {at} changes nothing in issue {number} as it stands."))
}

pub(super) fn bad_parent_row(at: usize) -> PlanRefusal {
    invalid(
        "bad_parent_row",
        format!("`parent_row` of row {at} must name the `key` of an earlier `create_issue` row."),
    )
}

fn bad_milestone_row(at: usize) -> PlanRefusal {
    invalid(
        "bad_milestone_row",
        format!(
            "`milestone_row` of row {at} must name the `key` of an earlier `create_milestone` row."
        ),
    )
}

/// The code of the refusal of PPT-FR-ELJI, which PPT-FR-DGAA logs with a count.
pub const ROWS_REFUSED: &str = "rows_refused";

/// The rows that one call refused: the place of each, counted from 1, and its
/// refusal.
pub type Refused = Vec<(usize, PlanRefusal)>;

/// PPT-FR-ELJI, PPT-FR-KOCG: the refusal of a call whose rows break rules.
/// One refused row keeps its own refusal. Several refused rows make one
/// **rows refused** refusal, with one line for each, in the order of their
/// places. `line` writes the line of one refused row.
pub fn refusal_of(
    mut refused: Refused,
    line: impl Fn(usize, &PlanRefusal) -> String,
) -> Result<(), PlanRefusal> {
    refused.sort_by_key(|(at, _)| *at);
    match refused.len() {
        0 => Ok(()),
        1 => Err(refused.remove(0).1),
        count => {
            let mut message = format!(
                "{count} rows were refused. Correct each one and send the call again. Nothing was proposed."
            );
            for (at, refusal) in &refused {
                message.push('\n');
                message.push_str(&line(*at, refusal));
            }
            Err(invalid(ROWS_REFUSED, message))
        }
    }
}

/// PPT-FR-ELJI: the line of one refused row of `rows`.
pub fn row_line(at: usize, refusal: &PlanRefusal) -> String {
    format!("Row {at}: {}", refusal.message)
}

/// PPT-FR-DGAA: the count of refused rows that a refusal carries, for the log
/// record. It is 1 for the refusal of one row.
pub fn refused_count(refusal: &PlanRefusal) -> usize {
    if refusal.code == ROWS_REFUSED {
        refusal.message.lines().count().saturating_sub(1)
    } else {
        1
    }
}

/// What the plan must be asked, from the rows (PPT-NFR: at most the labels, the
/// Types, and the Status options).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Needs {
    pub types: bool,
    pub labels: bool,
    /// PPT-FR-IPBW: a row names a milestone or a Status, so the plan is read
    /// from GitHub before the check.
    pub plan: bool,
    /// The plan issues that the modify rows name.
    pub numbers: Vec<u64>,
    /// A milestone row needs every milestone of the repository (PPT-NFR).
    pub milestones: bool,
    /// PPT-FR-CKTB: a row names an HLD part, so the HLD is read.
    pub hld: bool,
    /// PPT-FR-JCPZ, PPT-FR-IOEE to PPT-FR-WSPA: a row names an item of the
    /// Factory state, so that state is read.
    pub task_items: bool,
    /// PPT-FR-WSPA: the keys of the rows that `after` can name.
    pub change_keys: HashSet<String>,
    /// PPT-FR-IOEE: the Type of each `create_issue` row.
    pub create_types: HashMap<String, Option<String>>,
    /// PPT-FR-XVUJ: the key of the first new task of each parent row.
    pub first_tasks: HashMap<String, String>,
    /// PPT-FR-OIMA: the ticket of each row that takes one, by the key of the row.
    pub ticket_rows: HashMap<String, u64>,
    /// PPT-FR-OIMA: the tickets that the call reads from GitHub.
    pub tickets: Vec<u64>,
    /// PPT-FR-DYGT: a row is not a standalone task, so the call reads the plan.
    pub reads_plan: bool,
}

/// What the rows before a row hold: the keys of the `create_issue` rows, which
/// `parent_row` can name, the keys of the `create_milestone` rows, which
/// `milestone_row` can name, and the titles that the milestone rows use
/// (PPT-FR-MCRT).
#[derive(Debug, Default)]
pub struct Earlier<'a> {
    pub creates: HashSet<&'a str>,
    pub milestones: HashSet<&'a str>,
    pub titles: HashSet<String>,
    /// PPT-FR-DNJA: the source is a Flow file.
    pub flow: bool,
}

pub(super) fn names(list: &Option<Vec<String>>) -> &[String] {
    list.as_deref().unwrap_or(&[])
}

pub(super) fn given(text: &Option<String>) -> Option<&str> {
    text.as_deref().map(str::trim).filter(|t| !t.is_empty())
}

/// A field that only another kind of row has.
fn has_stray_field(op: &str, row: &PlanRowArg) -> bool {
    let task_only = row.task.is_some() || row.after.is_some();
    if (task_only && !changes::is_task_op(op))
        || ((row.ticket_only.is_some() || row.from_ticket.is_some()) && op != OP_CREATE)
    {
        return true;
    }
    if op == OP_TASK && row.task.is_some() {
        return true;
    }
    if op == OP_DROP_TASK && (row.name.is_some() || row.body.is_some() || row.after.is_some()) {
        return true;
    }
    if matches!(op, OP_MODIFY_TASK | OP_DROP_TASK)
        && (row.parent_issue.is_some() || row.title.is_some() || row.type_name.is_some())
    {
        return true;
    }
    let create_only = row.labels.is_some();
    let modify_only = row.labels_add.is_some()
        || row.labels_remove.is_some()
        || row.close_reason.is_some()
        || row.status.is_some();
    let task_only = row.name.is_some();
    let milestone_only = row.description.is_some() || row.due.is_some() || row.state.is_some();
    let issue_only = row.body.is_some()
        || row.priority.is_some()
        || row.hld.is_some()
        || row.type_name.is_some()
        || row.milestone.is_some()
        || row.milestone_row.is_some()
        || row.parent_issue.is_some()
        || row.parent_row.is_some();
    let number = row.number.is_some();
    match op {
        OP_CREATE => modify_only || number || task_only || milestone_only,
        OP_MODIFY => create_only || task_only || milestone_only,
        OP_CREATE_MILESTONE => {
            issue_only || create_only || modify_only || number || task_only || row.state.is_some()
        }
        OP_MODIFY_MILESTONE => issue_only || create_only || modify_only || task_only,
        _ => {
            create_only
                || modify_only
                || number
                || milestone_only
                || (op != OP_TASK && row.parent_row.is_some())
                || row.priority.is_some()
                || row.hld.is_some()
        }
    }
}

/// PPT-FR-PMQL, PPT-FR-OVKT to PPT-FR-QCTM: the checks that the arguments
/// alone decide. A rule of the call as a whole refuses at once (PPT-FR-MSQT).
/// The rules of one row are checked for every row, and the rows that break
/// one come back with their refusals (PPT-FR-ELJI).
pub fn check_shape(rows: &[PlanRowArg]) -> Result<(Needs, Refused), PlanRefusal> {
    check_shape_for(rows, false)
}

/// The same, for a Flow source where `flow` is true (PPT-FR-DNJA).
pub fn check_shape_for(rows: &[PlanRowArg], flow: bool) -> Result<(Needs, Refused), PlanRefusal> {
    // PPT-FR-RKWB: a batch of links alone can cover a whole scope.
    let limit = match rows.iter().all(PlanRowArg::sets_link_only) {
        true => MAX_LINK_ROWS,
        false => MAX_ROWS,
    };
    if rows.is_empty() || rows.len() > limit {
        return Err(bad_rows());
    }
    let mut keys = HashSet::new();
    for row in rows {
        let key = row.key.trim();
        if key.is_empty() || !keys.insert(key) {
            return Err(bad_rows());
        }
    }
    if changes::names_a_task_twice(rows.iter().filter_map(|r| r.task.as_deref())) {
        return Err(changes::named_twice());
    }
    let mut needs = Needs::default();
    let mut refused = Refused::new();
    let mut earlier = Earlier { flow, ..Earlier::default() };
    for row in rows {
        changes::note_row(&row.facts(), &mut needs);
    }
    if tickets::takes_one_twice(&needs) {
        return Err(bad_rows());
    }
    for (index, row) in rows.iter().enumerate() {
        let at = index + 1;
        if let Err(refusal) = check_row(row, at, &mut earlier, &mut needs) {
            refused.push((at, refusal));
        }
        note_earlier(row, &mut earlier);
    }
    Ok((needs, refused))
}

/// The keys that a row makes available to the rows after it.
pub fn note_earlier<'a>(row: &'a PlanRowArg, earlier: &mut Earlier<'a>) {
    match row.op.as_str() {
        OP_CREATE => {
            earlier.creates.insert(row.key.trim());
        }
        OP_CREATE_MILESTONE => {
            earlier.milestones.insert(row.key.trim());
        }
        _ => {}
    }
}

/// PPT-FR-OVKT to PPT-FR-QCTM, PPT-FR-MCRT, PPT-FR-MMOD: the checks of one row
/// that the arguments alone decide. `earlier` holds what the rows before it
/// hold. The key is checked by the caller.
pub fn check_row(
    row: &PlanRowArg,
    at: usize,
    earlier: &mut Earlier<'_>,
    needs: &mut Needs,
) -> Result<(), PlanRefusal> {
    let op = row.op.as_str();
    if !OPS.contains(&op) {
        return Err(bad_rows());
    }
    needs.reads_plan |= !super::standalone(row);
    // PPT-FR-DNJA, PPT-FR-CKTB.
    plan_fields::check_shape(row, at, earlier.flow, &mut needs.hld)?;
    if has_stray_field(op, row) {
        return Err(bad_rows());
    }
    if op == OP_CREATE_MILESTONE || op == OP_MODIFY_MILESTONE {
        return milestones::check_milestone_row(op, row, earlier, needs);
    }
    if changes::is_task_op(op) {
        // PPT-FR-WFCQ: a new task names an item of the plan or an earlier row,
        // never both.
        if let Some(parent) = &row.parent_row {
            if row.parent_issue.is_some() {
                return Err(bad_rows());
            }
            if !earlier.creates.contains(parent.trim()) {
                return Err(bad_parent_row(at));
            }
        }
        return changes::check_shape(row, at, needs);
    }
    check_issue_row(op, row, at, earlier, needs)
}

fn check_issue_row(
    op: &str,
    row: &PlanRowArg,
    at: usize,
    earlier: &Earlier<'_>,
    needs: &mut Needs,
) -> Result<(), PlanRefusal> {
    if row.title.is_some() && given(&row.title).is_none() {
        return Err(invalid("blank_title", BLANK_TITLE));
    }
    if op == OP_CREATE && row.from_ticket.is_none() && given(&row.title).is_none() {
        return Err(invalid("blank_title", BLANK_TITLE));
    }
    // PPT-FR-DPQP: a row gives `parent_issue` or `parent_row`, never both.
    if row.parent_issue.is_some() && row.parent_row.is_some() {
        return Err(bad_rows());
    }
    // PPT-FR-DPQP: on a new issue and on a changed issue alike.
    if let Some(parent) = &row.parent_row {
        if !earlier.creates.contains(parent.trim()) {
            return Err(bad_parent_row(at));
        }
    }
    // PPT-FR-MSRW: a row gives `milestone` or `milestone_row`, never both, and
    // `milestone_row` names an earlier `create_milestone` row.
    if row.milestone.is_some() && row.milestone_row.is_some() {
        return Err(bad_rows());
    }
    if let Some(key) = &row.milestone_row {
        if !earlier.milestones.contains(key.trim()) {
            return Err(bad_milestone_row(at));
        }
    }
    if given(&row.type_name).is_some() {
        needs.types = true;
    }
    if row.milestone.is_some() || row.status.is_some() {
        needs.plan = true;
    }
    if !names(&row.labels).is_empty() {
        needs.labels = true;
    }
    // PPT-FR-GOCD: the milestone and the parent of a ticket are looked up in the plan.
    if let Some(number) = row.from_ticket {
        needs.plan = true;
        needs.tickets.push(number);
    }
    if op == OP_CREATE {
        // PPT-FR-IOEE: whether the parent is a feature.
        needs.task_items |= row.ticket_only != Some(true) && row.parent_issue.is_some();
        return Ok(());
    }
    // PPT-FR-DNJA: a Flow row names an item id, read from the Flow file.
    if earlier.flow {
        return if row.number.is_some() { Ok(()) } else { Err(bad_rows()) };
    }
    let Some(number) = row.number_i64() else {
        return Err(bad_rows());
    };
    if let Some(reason) = &row.close_reason {
        if !["completed", "not_planned"].contains(&reason.trim()) {
            return Err(invalid("bad_close_reason", BAD_CLOSE_REASON));
        }
    }
    // PPT-FR-XOMU: a label in both lists.
    let lower = |l: &String| l.trim().to_lowercase();
    let removed: HashSet<String> = names(&row.labels_remove).iter().map(lower).collect();
    if names(&row.labels_add).iter().any(|l| removed.contains(&lower(l))) {
        return Err(bad_rows());
    }
    if let Ok(number) = u64::try_from(number) {
        needs.numbers.push(number);
        if !names(&row.labels_add).is_empty() || !names(&row.labels_remove).is_empty() {
            needs.labels = true;
        }
    }
    Ok(())
}

/// The spelling of the plan for a name of the model: an exact match, else a
/// match without case.
fn canonical<'a>(list: &'a [String], name: &str) -> Option<&'a str> {
    let name = name.trim();
    list.iter()
        .find(|c| c.as_str() == name)
        .or_else(|| list.iter().find(|c| c.eq_ignore_ascii_case(name)))
        .map(String::as_str)
}

/// PPT-FR-MADM: a repository with no issue Types, where only a setting gives an issue its
/// kind. The agent cannot change it, so it tells the author.
pub(super) const NO_TYPES: &str = "The repository offers no issue Types, so leave `type` out. The setting `Issues with no Type` of the project decides what such an issue is in the plan. Where it is not set, ask the author to set it.";

pub(super) fn unknown_type(name: &str) -> PlanRefusal {
    invalid("unknown_type", format!("The Type {} is not offered by the repository.", echo(name)))
}

fn unknown_label(name: &str) -> PlanRefusal {
    invalid(
        "unknown_label",
        format!(
            "The label {} does not exist in the repository. This tool creates no label. Use an existing label.",
            echo(name)
        ),
    )
}

pub(super) fn unknown_milestone(title: &str) -> PlanRefusal {
    invalid("unknown_milestone", format!("No milestone of the plan has the title {}.", echo(title)))
}

fn unknown_status(name: &str) -> PlanRefusal {
    invalid("unknown_status", format!("The Status {} is not an option of the Project.", echo(name)))
}

fn type_of(facts: &PlanFacts, name: &str) -> Result<String, PlanRefusal> {
    let offered = facts.types.as_deref().unwrap_or(&[]);
    if facts.types.is_some() && offered.is_empty() {
        return Err(invalid("unknown_type", NO_TYPES.to_string()));
    }
    canonical(offered, name).map(str::to_string).ok_or_else(|| unknown_type(name))
}

/// PPT-FR-OVKT: a milestone by its exact title.
fn milestone_of(facts: &PlanFacts, title: &str) -> Result<MilestoneRef, PlanRefusal> {
    facts
        .milestones
        .iter()
        .find(|m| m.title == title || m.title == title.trim())
        .map(|m| MilestoneRef { number: m.number.into(), title: m.title.clone() })
        .ok_or_else(|| unknown_milestone(title))
}

/// PPT-FR-XOMU: label names in the spelling of the repository, once each.
fn labels_of(facts: &PlanFacts, wanted: &[String]) -> Result<Vec<String>, PlanRefusal> {
    let known = facts.labels.as_deref().unwrap_or(&[]);
    let mut out: Vec<String> = Vec::new();
    for name in wanted {
        let label = canonical(known, name).ok_or_else(|| unknown_label(name))?;
        if !out.iter().any(|l| l == label) {
            out.push(label.to_string());
        }
    }
    Ok(out)
}

/// PPT-FR-DPQP: a plan issue named as a parent.
fn plan_parent(facts: &PlanFacts, number: &crate::map_plan::ItemArg) -> Result<u64, PlanRefusal> {
    number
        .as_i64()
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| facts.plan_numbers.contains(n))
        .ok_or_else(|| not_a_plan_issue(number))
}

/// PPT-FR-CKTB: whether the Type `issue_type` maps to a defect (DSR-FR-MKIG).
pub(super) fn is_defect(basis: &Basis, issue_type: Option<&str>) -> bool {
    issue_type
        .is_some_and(|t| basis.settings.map_type(Some(t)) == TypeMapping::Kind(IssueKind::Defect))
}

pub(super) fn waiting(key: &str, fields: RowFields) -> MapPlanRow {
    MapPlanRow {
        key: key.trim().to_string(),
        fields,
        state: RowState::Waiting,
        blocked_by: None,
        error: None,
        result: None,
        progress: None,
    }
}

/// PPT-FR-UZEK: the rows of the proposal, every one `waiting`. The rows at the
/// places of `refused` are not built again. Each row that the facts refuse is
/// added to `refused` (PPT-FR-ELJI).
pub fn build_rows(rows: &[PlanRowArg], basis: &Basis, refused: &mut Refused) -> Vec<MapPlanRow> {
    let skipped: HashSet<usize> = refused.iter().map(|(at, _)| *at).collect();
    let closing = closing_of(rows);
    let mut built = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let at = index + 1;
        if skipped.contains(&at) {
            continue;
        }
        match build_row(row, at, basis, &closing) {
            Ok(row) => built.push(row),
            Err(refusal) => refused.push((at, refusal)),
        }
    }
    built
}

/// PPT-FR-MCLR: the plan issues that a `modify_issue` row of `rows` closes.
pub fn closing_of(rows: &[PlanRowArg]) -> HashSet<u64> {
    rows.iter()
        .filter(|r| r.op == OP_MODIFY && given(&r.close_reason).is_some())
        .filter_map(|r| r.number_i64().and_then(|n| u64::try_from(n).ok()))
        .collect()
}

/// PPT-FR-UZEK: one `waiting` row, checked against the facts of the plan. `at`
/// is the place that a refusal names. `closing` holds the plan issues that a row
/// of the same proposal closes (PPT-FR-MCLR).
pub fn build_row(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    closing: &HashSet<u64>,
) -> Result<MapPlanRow, PlanRefusal> {
    if changes::is_task_op(&row.op) {
        return changes::build(row, at, basis).map(|fields| waiting(&row.key, fields));
    }
    let facts = match &basis.plan {
        Plan::Github(facts) => facts,
        // PPT-FR-UYZS: a Flow row is checked against the Flow file.
        Plan::Flow(doc) => return super::flow_rows::build_flow_row(row, at, basis, doc),
        // An issue row and a milestone row need a plan.
        Plan::None => return Err(bad_rows()),
    };
    let fields = match row.op.as_str() {
        OP_CREATE => RowFields::CreateIssue(create_fields(row, at, basis, facts)?),
        OP_MODIFY => RowFields::ModifyIssue(modify_fields(row, at, basis, facts)?),
        OP_CREATE_MILESTONE => return milestones::build_create_milestone(row, at, facts),
        OP_MODIFY_MILESTONE => {
            return milestones::build_modify_milestone(row, at, facts, closing);
        }
        _ => return Err(bad_rows()),
    };
    Ok(waiting(&row.key, fields))
}

/// PPT-FR-OVKT.
fn create_fields(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    facts: &PlanFacts,
) -> Result<CreateIssueFields, PlanRefusal> {
    let named_type = given(&row.type_name).map(|t| type_of(facts, t)).transpose()?;
    // PPT-FR-OIMA, PPT-FR-MADM.
    let ticket = tickets::facts_of(row, at, basis)?;
    let issue_type = match ticket {
        Some(ticket) => tickets::type_of(row, at, basis, ticket, named_type)?,
        None => named_type,
    };
    // PPT-FR-CKTB: only a defect takes a release.
    let defect = is_defect(basis, issue_type.as_deref());
    let release = plan_fields::release_of(row, at, defect)?.flatten();
    let priority = plan_fields::priority_of(row)?;
    let hld = plan_fields::hld_of(row, at, &basis.hld, &[])?.filter(|h| !h.is_empty());
    let milestone = match &row.milestone {
        Some(Some(title)) => Some(milestone_of(facts, title)?),
        _ => None,
    };
    let parent = match (&row.parent_issue, &row.parent_row) {
        (Some(Some(number)), _) => Some(ParentRef::Issue(plan_parent(facts, number)?.into())),
        (_, Some(key)) => Some(ParentRef::Row(key.trim().to_string())),
        _ => None,
    };
    if ticket.is_none() {
        changes::check_ticket(row, at, basis, issue_type.as_deref(), parent.as_ref())?;
    }
    let fields = CreateIssueFields {
        release,
        priority,
        hld,
        title: given(&row.title).unwrap_or_default().to_string(),
        body: row.body.clone().filter(|b| !b.trim().is_empty()),
        issue_type,
        milestone,
        milestone_row: row.milestone_row.as_ref().map(|k| k.trim().to_string()),
        parent,
        labels: labels_of(facts, names(&row.labels))?,
        ticket: None,
    };
    Ok(match ticket {
        Some(ticket) => tickets::over_ticket(row, basis, ticket, fields),
        None => fields,
    })
}

fn milestone_json(title: Option<&str>, number: Option<u64>) -> Value {
    match (title, number) {
        (Some(title), Some(number)) => json!({ "number": number, "title": title }),
        _ => Value::Null,
    }
}

fn change(field: &str, before: Value, after: Value) -> RowChange {
    RowChange { field: field.to_string(), before, after, added: None, removed: None, reason: None }
}

/// PPT-FR-KVFB to PPT-FR-YIFZ, MPR-FR-GKOL: a change to a plan issue, with the
/// value before and the value after of each changed field. A field that does
/// not change is not part of the row.
fn modify_fields(
    row: &PlanRowArg,
    at: usize,
    basis: &Basis,
    facts: &PlanFacts,
) -> Result<ModifyIssueFields, PlanRefusal> {
    let wanted = row.number.clone().unwrap_or(crate::map_plan::ItemArg::Int(0));
    let issue = plan_parent(facts, &wanted)
        .ok()
        .and_then(|n| facts.issues.get(&n))
        .ok_or_else(|| not_a_plan_issue(&wanted))?;
    let mut changes: Vec<RowChange> = Vec::new();
    if let Some(title) = given(&row.title).filter(|t| *t != issue.title) {
        changes.push(change("title", json!(issue.title), json!(title)));
    }
    if let Some(body) = row.body.as_ref().filter(|b| **b != issue.body) {
        changes.push(change("body", json!(issue.body), json!(body)));
    }
    if let Some(wanted) = given(&row.type_name) {
        let issue_type = type_of(facts, wanted)?;
        let same = issue.issue_type.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&issue_type));
        if !same {
            changes.push(change("type", json!(issue.issue_type), json!(issue_type)));
        }
    }
    if let Some(change) = milestone_change(row, issue, facts)? {
        changes.push(change);
    }
    if let Some(change) = parent_change(row, issue, facts)? {
        changes.push(change);
    }
    if let Some(change) = labels_change(row, issue, facts)? {
        changes.push(change);
    }
    if let Some(wanted) = given(&row.status) {
        let status = canonical(&facts.statuses, wanted).ok_or_else(|| unknown_status(wanted))?;
        if issue.status.as_deref() != Some(status) {
            changes.push(change("status", json!(issue.status), json!(status)));
        }
    }
    // PPT-FR-CKTB, MPR-FR-ZSCK: the plan fields. A release is for a defect,
    // as the issue is after the row.
    let type_after = changes
        .iter()
        .find(|c| c.field == "type")
        .and_then(|c| c.after.as_str().map(str::to_string))
        .or_else(|| issue.issue_type.clone());
    let release = plan_fields::release_of(row, at, is_defect(basis, type_after.as_deref()))?;
    let priority = plan_fields::priority_of(row)?;
    let linked = split_hld(&issue.body).1.unwrap_or_default();
    let hld = plan_fields::hld_of(row, at, &basis.hld, &linked)?;
    changes.extend(plan_fields::field_changes(release, priority, hld, |field| match field {
        "release" => json!(label_release(&issue.labels)),
        "priority" => json!(issue_priority(false, None, &issue.labels).map(|p| p.as_str())),
        "hld" => json!(split_hld(&issue.body).1.unwrap_or_default()),
        _ => Value::Null,
    }));
    if let Some(reason) = given(&row.close_reason) {
        // PPT-FR-JPFE: a close of an issue that is closed already.
        if issue.state != "open" {
            return Err(no_change(at, issue.number));
        }
        let mut close = change("close", json!("open"), json!("closed"));
        close.reason = Some(reason.to_string());
        changes.push(close);
    }
    if changes.is_empty() {
        return Err(no_change(at, issue.number));
    }
    Ok(ModifyIssueFields {
        number: issue.number.into(),
        title: issue.title.clone(),
        base_updated_at: issue.updated_at.clone(),
        changes,
    })
}

fn milestone_change(
    row: &PlanRowArg,
    issue: &PlanIssueDetail,
    facts: &PlanFacts,
) -> Result<Option<RowChange>, PlanRefusal> {
    let before = milestone_json(issue.milestone_title.as_deref(), issue.milestone);
    // PPT-FR-MSRW: the milestone of a row of the same proposal.
    if let Some(key) = &row.milestone_row {
        return Ok(Some(change("milestone", before, json!({ "row": key.trim() }))));
    }
    let after = match &row.milestone {
        None => return Ok(None),
        Some(None) => None,
        Some(Some(title)) => Some(milestone_of(facts, title)?),
    };
    if after.as_ref().and_then(|m| m.number.as_u64()) == issue.milestone {
        return Ok(None);
    }
    let after = after.map_or(Value::Null, |m| milestone_json(Some(&m.title), m.number.as_u64()));
    Ok(Some(change("milestone", before, after)))
}

fn parent_change(
    row: &PlanRowArg,
    issue: &PlanIssueDetail,
    facts: &PlanFacts,
) -> Result<Option<RowChange>, PlanRefusal> {
    let before = issue.parent.map_or(Value::Null, |p| json!({ "issue": p }));
    let after = match (&row.parent_issue, &row.parent_row) {
        (Some(Some(number)), _) => {
            let parent = plan_parent(facts, number)?;
            // A plan issue is never its own parent.
            if parent == issue.number {
                return Err(bad_rows());
            }
            if issue.parent == Some(parent) {
                return Ok(None);
            }
            json!({ "issue": parent })
        }
        (Some(None), _) => {
            if issue.parent.is_none() {
                return Ok(None);
            }
            Value::Null
        }
        (None, Some(key)) => json!({ "row": key.trim() }),
        (None, None) => return Ok(None),
    };
    Ok(Some(change("parent", before, after)))
}

/// PPT-FR-XOMU, MPR-FR-NGSK: labels to add and to remove, kept only where they
/// change the labels the issue has.
fn labels_change(
    row: &PlanRowArg,
    issue: &PlanIssueDetail,
    facts: &PlanFacts,
) -> Result<Option<RowChange>, PlanRefusal> {
    let add = labels_of(facts, names(&row.labels_add))?;
    let remove = labels_of(facts, names(&row.labels_remove))?;
    let held = |label: &String| issue.labels.iter().any(|l| l.eq_ignore_ascii_case(label));
    let added: Vec<String> = add.into_iter().filter(|l| !held(l)).collect();
    let removed: Vec<String> = remove.into_iter().filter(|l| held(l)).collect();
    if added.is_empty() && removed.is_empty() {
        return Ok(None);
    }
    let after: Vec<String> = issue
        .labels
        .iter()
        .filter(|l| !removed.iter().any(|r| r.eq_ignore_ascii_case(l)))
        .cloned()
        .chain(added.iter().cloned())
        .collect();
    let mut labels = change("labels", json!(issue.labels), json!(after));
    labels.added = Some(added);
    labels.removed = Some(removed);
    Ok(Some(labels))
}
