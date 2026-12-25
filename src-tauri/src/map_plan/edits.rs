//! MPR-FR-EDTS to MPR-FR-EDNC: the edits that the author makes to a row before
//! the accept. The edits are held in the tab until the accept
//! (`MPV-map-proposal-review.md` MPV-FR-LCDR), so this module only reads them
//! as an argument: it checks them (MPR-FR-EDVL), puts them over the fields of
//! the row, and names the fields that changed. It writes nothing.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use super::errors::{error, field_invalid, ERR_LABEL_UNKNOWN_CODE, ERR_STATUS_UNKNOWN_CODE};
use super::model::{
    CreateIssueFields, MapPlanError, MapPlanRow, MilestoneRef, ModifyIssueFields, NewDraftFields,
    ParentRef, RowChange, RowFields,
};
use crate::delivery::github::plan_reads::{CatalogIssue, PlanIssueDetail};

/// A field that can be absent, `null`, or a value: `Some(None)` is `null`.
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// MPR-FR-EDTS: the edited fields of one row. A field that is present is an
/// edit. `null` removes a Type, a milestone, or a parent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RowEdits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    pub issue_type: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub milestone: Option<Option<MilestoneRef>>,
    #[serde(default, deserialize_with = "nullable")]
    pub parent: Option<Option<ParentRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels_add: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels_remove: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

impl RowEdits {
    /// The names of the fields that this value sets, in a fixed order.
    fn present(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let mut note = |on: bool, name: &'static str| {
            if on {
                out.push(name)
            }
        };
        note(self.title.is_some(), "title");
        note(self.body.is_some(), "body");
        note(self.issue_type.is_some(), "type");
        note(self.milestone.is_some(), "milestone");
        note(self.parent.is_some(), "parent");
        note(
            self.labels.is_some() || self.labels_add.is_some() || self.labels_remove.is_some(),
            "labels",
        );
        note(self.status.is_some(), "status");
        note(self.close.is_some(), "close");
        note(self.name.is_some(), "name");
        note(self.prompt.is_some(), "prompt");
        out
    }

    /// Whether the value sets no field.
    pub fn is_empty(&self) -> bool {
        self.present().is_empty()
    }

    /// Whether the value changes the labels of a changed issue. Then the value
    /// before of the labels needs a read of GitHub.
    pub fn touches_labels(&self) -> bool {
        self.labels_add.is_some() || self.labels_remove.is_some()
    }
}

/// MPR-FR-EDST: the issue of a `modify_issue` row as the plan holds it now. The
/// values before of an edited field that the agent did not change come from it.
#[derive(Clone, Debug)]
pub struct IssueNow {
    pub issue: PlanIssueDetail,
    /// True where `issue.labels` is the list that GitHub gave.
    pub labels_known: bool,
}

/// What the edits made of a row.
#[derive(Debug)]
pub struct Edited {
    /// The fields of the row with the edits over them.
    pub fields: RowFields,
    /// The names of the fields that really changed. An edit that equals the
    /// value of the row is not one of them.
    pub names: Vec<String>,
    /// The catalog names that the edits set, to check against the plan.
    pub types: Vec<String>,
    pub milestones: Vec<u64>,
    pub labels: Vec<String>,
    pub statuses: Vec<String>,
    pub parent_issues: Vec<u64>,
    /// The number of the issue of a `modify_issue` row. A parent must not
    /// lead back to it.
    pub own_issue: Option<u64>,
    /// The issue that the chain of an edited parent row ends at, where the
    /// last row of the chain has an issue as its parent.
    pub chain_issue: Option<u64>,
}

fn allowed(fields: &RowFields) -> &'static [&'static str] {
    match fields {
        RowFields::CreateIssue(_) => &["title", "body", "type", "milestone", "parent", "labels"],
        RowFields::ModifyIssue(_) => {
            &["title", "body", "type", "milestone", "parent", "labels", "status", "close"]
        }
        RowFields::NewDraft(_) => &["name", "prompt"],
        _ => &[],
    }
}

/// MPR-FR-EDVL: the parent row must be an earlier `create_issue` row of the
/// proposal, never the row itself, and never a cycle. The answer is the issue
/// at the end of the chain of parent rows, where the chain has one: the caller
/// checks that it does not lead back to the issue of the row.
fn check_parent_row(
    rows: &[MapPlanRow],
    at: usize,
    key: &str,
) -> Result<Option<u64>, MapPlanError> {
    let Some(index) = rows.iter().position(|r| r.key == key).filter(|i| *i < at) else {
        return Err(field_invalid(
            "parent",
            "the parent row is not an earlier row of the proposal",
        ));
    };
    if !matches!(rows[index].fields, RowFields::CreateIssue(_)) {
        return Err(field_invalid("parent", "the parent row does not make an issue"));
    }
    let mut cursor = index;
    for _ in 0..=rows.len() {
        let RowFields::CreateIssue(fields) = &rows[cursor].fields else {
            return Ok(None);
        };
        match &fields.parent {
            Some(ParentRef::Issue(number)) => return Ok(number.as_u64()),
            Some(ParentRef::Row(next)) if *next == rows[at].key => break,
            Some(ParentRef::Row(next)) => match rows.iter().position(|r| r.key == *next) {
                Some(found) => cursor = found,
                None => return Ok(None),
            },
            None => return Ok(None),
        }
    }
    Err(field_invalid("parent", "the parent makes a cycle"))
}

/// MPR-FR-MNTY: the edits of the author check their names against the GitHub
/// plan, so an edit names a GitHub number. A Flow item id is refused.
fn github_number(number: &super::model::PlanNumber, field: &str) -> Result<u64, MapPlanError> {
    number.as_u64().ok_or_else(|| field_invalid(field, "an edit names a GitHub number"))
}

fn label_set(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if !name.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    out
}

fn same_names(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| y.eq_ignore_ascii_case(x)))
}

fn parent_json(parent: &Option<ParentRef>) -> Value {
    match parent {
        None => Value::Null,
        Some(ParentRef::Issue(n)) => json!({ "issue": n }),
        Some(ParentRef::Row(key)) => json!({ "row": key }),
    }
}

fn milestone_json(milestone: &Option<MilestoneRef>) -> Value {
    match milestone {
        None => Value::Null,
        Some(m) => json!({ "number": m.number, "title": m.title }),
    }
}

/// Put `after` in the change of `field`. A new change takes `before` as its
/// value before. Where `after` equals the value before, the change leaves the
/// row (MPR-FR-GKOL). Returns whether the row changed.
fn set_change(
    changes: &mut Vec<RowChange>,
    field: &str,
    (before, after): (Value, Value),
    reason: Option<String>,
) -> bool {
    let at = changes.iter().position(|c| c.field == field);
    if let Some(i) = at {
        if changes[i].after == after && changes[i].reason == reason {
            return false;
        }
        if changes[i].before == after {
            changes.remove(i);
            return true;
        }
        changes[i].after = after;
        changes[i].reason = reason;
        return true;
    }
    if before == after {
        return false;
    }
    changes.push(RowChange {
        field: field.to_string(),
        before,
        after,
        added: None,
        removed: None,
        reason,
    });
    true
}

/// The change of the labels of an edit, as `labels_change` of
/// `propose_plan_changes` makes it. `before` is the labels of the issue, where
/// they are known: then a label to add that the issue has, and a label to
/// remove that it lacks, leave the change, and the change holds the labels
/// before and after. `None` where nothing is left.
fn labels_of_edit(
    before: Option<&[String]>,
    add: Vec<String>,
    remove: Vec<String>,
) -> Option<RowChange> {
    let (added, removed, held) = match before {
        Some(labels) => {
            let has = |l: &String| labels.iter().any(|x| x.eq_ignore_ascii_case(l));
            let added: Vec<String> = add.into_iter().filter(|l| !has(l)).collect();
            let removed: Vec<String> = remove.into_iter().filter(|l| has(l)).collect();
            (added, removed, Some(labels))
        }
        None => (add, remove, None),
    };
    if added.is_empty() && removed.is_empty() {
        return None;
    }
    let (before, after) = match held {
        Some(labels) => {
            let after: Vec<String> = labels
                .iter()
                .filter(|l| !removed.iter().any(|r| r.eq_ignore_ascii_case(l)))
                .cloned()
                .chain(added.iter().cloned())
                .collect();
            (json!(labels), json!(after))
        }
        None => (Value::Null, Value::Null),
    };
    Some(RowChange {
        field: "labels".into(),
        before,
        after,
        added: Some(added),
        removed: Some(removed),
        reason: None,
    })
}

fn edit_modify(
    (rows, at): (&[MapPlanRow], usize),
    fields: &ModifyIssueFields,
    edits: &RowEdits,
    now: Option<&IssueNow>,
    out: &mut Edited,
) -> Result<RowFields, MapPlanError> {
    let Some(now) = now else {
        return Err(error(
            super::errors::ERR_FIELD_INVALID,
            "The issue of the row is not known, so the row takes no edit.",
        ));
    };
    let issue = &now.issue;
    out.own_issue = Some(github_number(&fields.number, "number")?);
    let mut next = fields.clone();
    let mut touched: Vec<&str> = Vec::new();
    if let Some(title) = &edits.title {
        if title.trim().is_empty() {
            return Err(field_invalid("title", "the title is empty"));
        }
        if set_change(&mut next.changes, "title", (json!(issue.title), json!(title)), None) {
            touched.push("title");
        }
    }
    if let Some(body) = &edits.body {
        if set_change(&mut next.changes, "body", (json!(issue.body), json!(body)), None) {
            touched.push("body");
        }
    }
    if let Some(issue_type) = &edits.issue_type {
        // The GDP write cannot remove a Type, so no edit asks for it.
        let Some(name) = issue_type else {
            return Err(field_invalid("type", "a Type cannot be removed"));
        };
        out.types.push(name.clone());
        let before = json!(issue.issue_type);
        if set_change(&mut next.changes, "type", (before, json!(name)), None) {
            touched.push("type");
        }
    }
    if let Some(milestone) = &edits.milestone {
        if let Some(m) = milestone {
            out.milestones.push(github_number(&m.number, "milestone")?);
        }
        let before = match (issue.milestone, &issue.milestone_title) {
            (Some(number), Some(title)) => json!({ "number": number, "title": title }),
            _ => Value::Null,
        };
        if set_change(&mut next.changes, "milestone", (before, milestone_json(milestone)), None) {
            touched.push("milestone");
        }
    }
    if let Some(parent) = &edits.parent {
        match parent {
            Some(ParentRef::Issue(n)) if *n == fields.number => {
                return Err(field_invalid("parent", "an issue cannot be its own parent"));
            }
            Some(ParentRef::Issue(n)) => out.parent_issues.push(github_number(n, "parent")?),
            Some(ParentRef::Row(key)) => out.chain_issue = check_parent_row(rows, at, key)?,
            None => {}
        }
        let before = issue.parent.map_or(Value::Null, |p| json!({ "issue": p }));
        if set_change(&mut next.changes, "parent", (before, parent_json(parent)), None) {
            touched.push("parent");
        }
    }
    if edits.labels.is_some() {
        return Err(field_invalid("labels", "a changed issue takes labels to add and to remove"));
    }
    if edits.labels_add.is_some() || edits.labels_remove.is_some() {
        let held = next.changes.iter().find(|c| c.field == "labels");
        let add = label_set(
            edits.labels_add.as_deref().or(held.and_then(|c| c.added.as_deref())).unwrap_or(&[]),
        );
        let remove = label_set(
            edits
                .labels_remove
                .as_deref()
                .or(held.and_then(|c| c.removed.as_deref()))
                .unwrap_or(&[]),
        );
        if add.iter().any(|a| remove.iter().any(|r| r.eq_ignore_ascii_case(a))) {
            return Err(field_invalid("labels", "a label is in both lists"));
        }
        let same = held.is_some_and(|c| {
            same_names(&add, c.added.as_deref().unwrap_or(&[]))
                && same_names(&remove, c.removed.as_deref().unwrap_or(&[]))
        });
        if !same {
            touched.push("labels");
        }
        // The labels of the issue before: those of the change of the agent, or
        // those that GitHub gave. Where neither is known, they stay unknown.
        let before: Option<Vec<String>> = match held {
            Some(c) => c
                .before
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()),
            None => now.labels_known.then(|| issue.labels.clone()),
        };
        let change = labels_of_edit(before.as_deref(), add, remove);
        next.changes.retain(|c| c.field != "labels");
        if let Some(change) = change {
            out.labels.extend(
                change.added.iter().flatten().chain(change.removed.iter().flatten()).cloned(),
            );
            next.changes.push(change);
        }
    }
    if let Some(status) = &edits.status {
        out.statuses.push(status.clone());
        let before = json!(issue.status);
        if set_change(&mut next.changes, "status", (before, json!(status)), None) {
            touched.push("status");
        }
    }
    if let Some(close) = &edits.close {
        let held = next.changes.iter().position(|c| c.field == "close");
        match close.as_str() {
            "none" => {
                if let Some(i) = held {
                    next.changes.remove(i);
                    touched.push("close");
                }
            }
            "completed" | "not_planned" => {
                let change = (json!("open"), json!("closed"));
                if set_change(&mut next.changes, "close", change, Some(close.clone())) {
                    touched.push("close");
                }
            }
            _ => return Err(field_invalid("close", "the close state is unknown")),
        }
    }
    out.names.extend(touched.iter().map(|n| n.to_string()));
    Ok(RowFields::ModifyIssue(next))
}

fn edit_create(
    rows: &[MapPlanRow],
    at: usize,
    fields: &CreateIssueFields,
    edits: &RowEdits,
    out: &mut Edited,
) -> Result<RowFields, MapPlanError> {
    let mut next = fields.clone();
    if let Some(title) = &edits.title {
        if title.trim().is_empty() {
            return Err(field_invalid("title", "the title is empty"));
        }
        if *title != next.title {
            next.title = title.clone();
            out.names.push("title".into());
        }
    }
    if let Some(body) = &edits.body {
        let body = (!body.is_empty()).then(|| body.clone());
        if body != next.body {
            next.body = body;
            out.names.push("body".into());
        }
    }
    if let Some(issue_type) = &edits.issue_type {
        if let Some(name) = issue_type {
            out.types.push(name.clone());
        }
        if *issue_type != next.issue_type {
            next.issue_type = issue_type.clone();
            out.names.push("type".into());
        }
    }
    if let Some(milestone) = &edits.milestone {
        if let Some(m) = milestone {
            out.milestones.push(github_number(&m.number, "milestone")?);
        }
        if *milestone != next.milestone || next.milestone_row.is_some() {
            next.milestone = milestone.clone();
            next.milestone_row = None;
            out.names.push("milestone".into());
        }
    }
    if let Some(parent) = &edits.parent {
        match parent {
            Some(ParentRef::Issue(n)) => out.parent_issues.push(github_number(n, "parent")?),
            Some(ParentRef::Row(key)) => {
                check_parent_row(rows, at, key)?;
            }
            None => {}
        }
        if *parent != next.parent {
            next.parent = parent.clone();
            out.names.push("parent".into());
        }
    }
    if edits.labels_add.is_some() || edits.labels_remove.is_some() {
        return Err(field_invalid("labels", "a new issue takes one list of labels"));
    }
    if let Some(labels) = &edits.labels {
        let labels = label_set(labels);
        out.labels.extend(labels.iter().cloned());
        if !same_names(&labels, &next.labels) {
            next.labels = labels;
            out.names.push("labels".into());
        }
    }
    Ok(RowFields::CreateIssue(next))
}

/// MPR-FR-GOKE: the fields of the new issue or the new change at `at` with
/// `edits` over them. It reads no plan, so it checks the shape of the edits
/// alone.
pub fn edited_fields(
    rows: &[MapPlanRow],
    at: usize,
    edits: &RowEdits,
) -> Result<RowFields, MapPlanError> {
    if edits.is_empty() {
        return Ok(rows[at].fields.clone());
    }
    edited_row(rows, at, edits, None).map(|e| e.fields)
}

/// MPR-FR-EDTS, MPR-FR-EDVL: the row at `at` with `edits` over its fields. It
/// checks what needs no read of the plan. A refusal is `field_invalid`.
pub fn edited_row(
    rows: &[MapPlanRow],
    at: usize,
    edits: &RowEdits,
    now: Option<&IssueNow>,
) -> Result<Edited, MapPlanError> {
    let kind_fields = &rows[at].fields;
    let allowed = allowed(kind_fields);
    if let Some(name) = edits.present().into_iter().find(|n| !allowed.contains(n)) {
        return Err(field_invalid(name, "the row has no such field"));
    }
    let mut out = Edited {
        fields: kind_fields.clone(),
        names: Vec::new(),
        types: Vec::new(),
        milestones: Vec::new(),
        labels: Vec::new(),
        statuses: Vec::new(),
        parent_issues: Vec::new(),
        own_issue: None,
        chain_issue: None,
    };
    out.fields = match kind_fields {
        RowFields::CreateIssue(f) => edit_create(rows, at, f, edits, &mut out)?,
        RowFields::ModifyIssue(f) => edit_modify((rows, at), f, edits, now, &mut out)?,
        RowFields::NewDraft(f) => {
            let mut next: NewDraftFields = f.clone();
            if let Some(name) = &edits.name {
                if name.trim().is_empty() {
                    return Err(field_invalid("name", "the name is empty"));
                }
                if *name != next.name {
                    next.name = name.clone();
                    out.names.push("name".into());
                }
            }
            if let Some(prompt) = &edits.prompt {
                if *prompt != next.body {
                    next.body = prompt.clone();
                    out.names.push("prompt".into());
                }
            }
            RowFields::NewDraft(next)
        }
        _ => return Err(error(super::errors::ERR_FIELD_INVALID, "The row takes no edit.")),
    };
    Ok(out)
}

/// MPR-FR-EDVL: check the names that the edits set against the plan catalog,
/// before any write. A label that the repository lacks is `label_unknown`, a
/// Status that the Project lacks is `status_unknown`, and another name that the
/// plan lacks is `field_invalid`. A catalog that cannot be read refuses with
/// its own typed error.
pub fn check_against_plan<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    edited: &Edited,
) -> Result<(), MapPlanError> {
    let needs_catalog = !(edited.types.is_empty()
        && edited.milestones.is_empty()
        && edited.labels.is_empty()
        && edited.statuses.is_empty());
    if needs_catalog {
        let catalog = crate::delivery::github::plan_reads::plan_catalog_blocking(app)
            .map_err(|e| error(&e.code, &e.message))?;
        for name in &edited.types {
            if !catalog.types.iter().any(|t| t.eq_ignore_ascii_case(name)) {
                return Err(field_invalid("type", "the repository does not offer the Type"));
            }
        }
        for number in &edited.milestones {
            if !catalog.milestones.iter().any(|m| m.number == *number) {
                return Err(field_invalid("milestone", "the repository has no such milestone"));
            }
        }
        for name in &edited.statuses {
            if !catalog.statuses.iter().any(|s| s.eq_ignore_ascii_case(name)) {
                return Err(error(
                    ERR_STATUS_UNKNOWN_CODE,
                    "The Status field of the Project has no such option.",
                ));
            }
        }
        if let Some(known) = &catalog.labels {
            for name in &edited.labels {
                if !known.iter().any(|k| k.eq_ignore_ascii_case(name)) {
                    return Err(error(
                        ERR_LABEL_UNKNOWN_CODE,
                        "The repository has no label with that name.",
                    ));
                }
            }
        }
    }
    if !edited.parent_issues.is_empty() || edited.chain_issue.is_some() {
        let plan = crate::delivery::github::plan_reads::plan_issue_list(app)
            .map_err(|e| error(&e.code, &e.message))?;
        if edited.parent_issues.iter().any(|n| !plan.iter().any(|i| i.number == *n)) {
            return Err(field_invalid("parent", "the parent is not an issue of the plan"));
        }
        // MPR-FR-EDVL: the parents of the plan issues must not lead back to the
        // issue of the row.
        if let Some(own) = edited.own_issue {
            let starts = edited.parent_issues.iter().chain(edited.chain_issue.iter());
            if starts.into_iter().any(|start| chain_reaches(&plan, *start, own)) {
                return Err(field_invalid("parent", "the parent makes a cycle"));
            }
        }
    }
    Ok(())
}

/// Whether the chain of parents from `start` reaches `target`, `start` too.
fn chain_reaches(plan: &[CatalogIssue], start: u64, target: u64) -> bool {
    let mut cursor = Some(start);
    for _ in 0..=plan.len() {
        match cursor {
            Some(n) if n == target => return true,
            Some(n) => cursor = plan.iter().find(|i| i.number == n).and_then(|i| i.parent),
            None => return false,
        }
    }
    // A chain longer than the plan is a loop that does not hold the target.
    false
}
