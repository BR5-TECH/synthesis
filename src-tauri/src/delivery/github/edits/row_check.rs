//! MPR-FR-RTGH, GDP-FR-GBDF: the stale check of an accepted row that changes a
//! plan issue. It compares the fields of the row with their values at the
//! proposal, so a change of another field, or a comment, does not fail the row.

use serde_json::Value;

use super::rows::IssueChangeRow;
use super::seen::changed_to;
use super::*;
use crate::delivery::github::plan_fields::split_hld;

/// The text of a value at the proposal. `null` and blank text are no value.
fn text(value: &str) -> Option<String> {
    let text = value.replace("\r\n", "\n").trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn number(value: &Value, key: &str) -> Option<u64> {
    value.as_u64().or_else(|| value.get(key).and_then(Value::as_u64))
}

/// `changed_on_tracker` that names the field and the value that GitHub holds.
fn stale(field: &str, current: Option<String>) -> DeliveryError {
    let mut error = changed_to(current);
    if let Some(conflict) = &mut error.conflict {
        conflict.field = Some(field.to_string());
    }
    error
}

impl TrackerEdit<'_> {
    /// Read the issue of the row, and refuse with `changed_on_tracker` where a
    /// field that the row still has to write differs from its value at the
    /// proposal. Answers the `updated_at` that the first write names.
    pub(super) fn check_row(&mut self, row: &IssueChangeRow) -> Result<String, DeliveryError> {
        let fresh = self
            .adapter
            .read_issue(row.number)
            .map_err(|c| github_error(&c))?
            .ok_or_else(not_found)?;
        self.read.replace_issue(fresh.clone());
        let open = row.before.iter().filter(|(f, _)| !row.fields_done.contains(f));
        if fresh.updated_at != row.base_updated_at {
            for (field, before) in open.clone() {
                let was = before.as_str().and_then(text);
                let (same, current) = match field.as_str() {
                    "title" => (was == text(&fresh.title), text(&fresh.title)),
                    "body" => {
                        let now = split_hld(&fresh.body).0;
                        (was == text(&fresh.body) || was == text(&now), text(&now))
                    }
                    "type" => (was == fresh.issue_type, fresh.issue_type.clone()),
                    "milestone" => {
                        let same = number(before, "number") == fresh.milestone;
                        (same, fresh.milestone.map(milestone_id))
                    }
                    "parent" => {
                        let now = fresh.parent.as_ref().map(|p| p.number);
                        (number(before, "issue") == now, now.map(issue_id))
                    }
                    // Two changes of a set do not undo each other, the Status
                    // is compared below, and a close refuses a closed issue.
                    "labels" | "status" | "close" => (true, None),
                    // The release, the priority, and the HLD line are parts of
                    // the labels and of the body, so they keep the strict check.
                    _ => (false, None),
                };
                if !same {
                    return Err(stale(field, current));
                }
            }
        }
        // A change of the Status does not have to move `updated_at`.
        if let Some((_, before)) = open.clone().find(|(f, _)| f == "status") {
            let now = self
                .adapter
                .read_issue_detail(row.number, self.project_id)
                .map_err(|c| github_error(&c))?
                .ok_or_else(not_found)?
                .status;
            self.read.set_status(row.number, now.clone());
            if before.as_str().and_then(text) != now {
                return Err(stale("status", now));
            }
        }
        Ok(fresh.updated_at)
    }
}
