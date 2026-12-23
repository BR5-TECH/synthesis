//! GDP-FR-GBDF: the stale check of an edit that names the value that the
//! author saw.
//!
//! An edit of one field compares that field alone, so a comment or a change of
//! another field on the tracker does not refuse it. A refusal gives the value
//! that the tracker holds now. An edit that adds to or removes from a set (the
//! labels, the assignees, the blockers) compares nothing: two such edits do
//! not undo each other.

use super::*;

/// The value of the field as the author saw it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenValue {
    /// `null` for a field with no value, and for an edit of a set.
    pub value: Option<String>,
}

/// The one field that an edit replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Title,
    Description,
    Due,
    Kind,
    Status,
    Milestone,
}

/// What an edit is compared by: its field with the value seen, or nothing for
/// an edit of a set.
#[derive(Clone, Debug)]
pub struct Seen {
    field: Option<Field>,
    value: Option<String>,
}

impl Seen {
    /// `None` where the edit is of no field and of no set: it keeps the check
    /// of `updated_at`.
    pub fn of(edit: &GithubDeliveryEdit, seen: Option<SeenValue>) -> Option<Self> {
        let field = match edit {
            GithubDeliveryEdit::Rename { .. } => Some(Field::Title),
            GithubDeliveryEdit::SetDescription { .. } => Some(Field::Description),
            GithubDeliveryEdit::SetDue { .. } => Some(Field::Due),
            GithubDeliveryEdit::SetKind { .. } => Some(Field::Kind),
            GithubDeliveryEdit::SetStatus { .. } => Some(Field::Status),
            GithubDeliveryEdit::SetMilestone { .. } => Some(Field::Milestone),
            GithubDeliveryEdit::SetLabels { .. }
            | GithubDeliveryEdit::CreateLabel { .. }
            | GithubDeliveryEdit::SetAssignees { .. }
            | GithubDeliveryEdit::AddEdge { .. }
            | GithubDeliveryEdit::RemoveEdge { .. } => None,
            _ => return None,
        };
        seen.map(|s| Seen { field, value: s.value })
    }
}

/// `changed_on_tracker` with the value that the tracker holds now.
pub(super) fn changed_to(current: Option<String>) -> DeliveryError {
    let mut error = changed_on_tracker();
    error.conflict = Some(Box::new(FieldConflict { current, field: None }));
    error
}

impl TrackerEdit<'_> {
    /// Compare the field of the edit with the item as the read cache holds it
    /// now, after `check_fresh` read it. The `Status` is no part of that read,
    /// and a change of it does not have to move `updated_at`, so it is read here.
    pub(super) fn check_seen(&mut self, item: PlanRef, seen: &Seen) -> Result<(), DeliveryError> {
        let Some(field) = seen.field else { return Ok(()) };
        let text = |s: &str| (!s.trim().is_empty()).then(|| s.to_string());
        let current = match (item, field) {
            (PlanRef::Issue(n), Field::Status) => {
                let now = self
                    .adapter
                    .read_issue_detail(n, self.project_id)
                    .map_err(|c| github_error(&c))?
                    .ok_or_else(not_found)?
                    .status;
                self.read.set_status(n, now.clone());
                now
            }
            (PlanRef::Issue(n), _) => {
                let issue = self.read.issue(n).ok_or_else(not_found)?;
                match field {
                    Field::Title => text(&issue.title),
                    Field::Description => {
                        text(&super::super::plan_fields::split_hld(&issue.body).0)
                    }
                    Field::Milestone => issue.milestone.map(milestone_id),
                    Field::Kind => match self.settings.map_type(issue.issue_type.as_deref()) {
                        TypeMapping::Kind(kind) => Some(kind_name(kind).to_string()),
                        _ => None,
                    },
                    Field::Due | Field::Status => None,
                }
            }
            (PlanRef::Milestone(m), _) => {
                let milestone = self.read.milestone(m).ok_or_else(not_found)?;
                match field {
                    Field::Title => text(&milestone.title),
                    Field::Description => {
                        text(&super::super::plan_fields::split_release(&milestone.description).0)
                    }
                    Field::Due => milestone.due.clone(),
                    _ => None,
                }
            }
        };
        let seen = seen.value.as_deref().and_then(text);
        // The line ends of a body can differ, because GitHub stores what a browser sends.
        let same =
            |v: &Option<String>| v.as_deref().map(|t| t.replace("\r\n", "\n").trim().to_string());
        if same(&current) == same(&seen) {
            return Ok(());
        }
        Err(changed_to(current))
    }
}

fn kind_name(kind: IssueKind) -> &'static str {
    match kind {
        IssueKind::Epic => "epic",
        IssueKind::Feature => "feature",
        IssueKind::Task => "task",
        IssueKind::Defect => "defect",
    }
}
