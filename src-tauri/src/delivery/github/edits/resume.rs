//! GDP-FR-WIJB, GDP-FR-RXUD, GDP-FR-LQWE: the partial result of an issue edit
//! that stopped after a write, and the resume of the edit from it.
//!
//! A create of a plan row is three writes: the issue, its Project item, and
//! its parent. When a later write fails, the issue exists on GitHub. The
//! partial result names it, so a resume makes only the writes that are not
//! done and never creates the issue a second time.

use serde::{Deserialize, Serialize};

use super::*;

/// GDP-FR-WIJB: an issue that a create made, and which of the later writes of
/// the create are done.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedIssue {
    pub number: u64,
    pub url: String,
    pub node_id: String,
    /// The issue is an item of the selected Project.
    pub project_item: bool,
    /// The parent of the issue is set, or the create names no parent.
    pub parent: bool,
}

/// GDP-FR-WIJB: what an issue edit wrote before it stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialWrite {
    /// The issue of a create.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<CreatedIssue>,
    /// The fields of a field edit that are written, in the order written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields_done: Vec<String>,
    /// The `updated_at` of the issue after the last write of a field edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_after: Option<String>,
}

/// GDP-FR-RXUD, GDP-FR-LQWE: where a resumed create starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CreateResume {
    /// The issue that an earlier attempt made, where it is known.
    pub issue: Option<CreatedIssue>,
    /// The RFC 3339 instant from which a lookup finds an issue that an
    /// earlier attempt made, where none is known.
    pub since: String,
    /// GDP-FR-LQWE: the titles of the earlier attempts, where they can differ
    /// from the title of the row.
    pub titles: Vec<String>,
}

impl TrackerEdit<'_> {
    /// GDP-FR-UDOL, GDP-FR-MSVS, GDP-FR-WIJB: make the writes of a create
    /// after the create of `issue`: its Project item and its parent. `progress`
    /// names the writes that are done. A failure carries the partial result.
    pub(super) fn finish_new_issue(
        &mut self,
        issue: TrackerIssue,
        parent: Option<u64>,
        mut progress: CreatedIssue,
        mut writes: Writes,
    ) -> Result<(u64, String), DeliveryError> {
        let number = issue.number;
        let url = issue.url.clone();
        progress.number = number;
        progress.url = url.clone();
        progress.node_id = issue.node_id.clone();
        if parent.is_none() {
            progress.parent = true;
        }
        let result = self.finish_steps(issue, parent, &mut progress, &mut writes);
        let mut changed = vec![PlanRef::Issue(number)];
        changed.extend(parent.map(PlanRef::Issue));
        self.refresh(&changed);
        // GDP-FR-MSVS, DSR-FR-ULON, GDP-FR-WIJB: a partial create names the
        // issue it made, so a publish journals it and a resume does not make
        // it twice.
        result.map(|_| (number, url.clone())).map_err(|mut e| {
            e.created_urls = Some(vec![url]);
            e.set_partial(PartialWrite { issue: Some(progress), ..Default::default() });
            e
        })
    }

    fn finish_steps(
        &mut self,
        issue: TrackerIssue,
        parent: Option<u64>,
        progress: &mut CreatedIssue,
        writes: &mut Writes,
    ) -> Result<(), DeliveryError> {
        let number = issue.number;
        // GDP-FR-RXUD: the Project item is written where it is not done, or
        // where the read cache does not hold it. Adding an item that exists
        // gives the existing item.
        if !progress.project_item || self.read.item_id_of(number).is_none() {
            let item_id =
                writes.run(self.adapter.add_project_item(self.project_id, &issue.node_id))?;
            if self.read.item_id_of(number).is_none() {
                self.read.push_issue(item_id, issue);
            }
            progress.project_item = true;
        }
        if let Some(parent) = parent.filter(|_| !progress.parent) {
            writes.run(self.adapter.set_parent(number, None, Some(parent)))?;
            progress.parent = true;
        }
        Ok(())
    }

    /// GDP-FR-RXUD, GDP-FR-LQWE: resume the create of a row. A known issue is
    /// read again and finished. With no known issue, a lookup finds an issue
    /// that an earlier attempt made, and only where none exists is the issue
    /// created.
    pub(super) fn resume_create(
        &mut self,
        row: &NewIssueRow,
        from: &CreateResume,
    ) -> Result<(u64, String), DeliveryError> {
        let (issue, progress) = match &from.issue {
            Some(known) => {
                let issue = self.adapter.read_issue(known.number).map_err(|c| github_error(&c))?;
                let issue = issue.ok_or_else(|| {
                    refusal(
                        ERR_TRACKER_ITEM_NOT_FOUND,
                        "The issue that the earlier attempt created no longer exists on GitHub.",
                    )
                })?;
                (issue, known.clone())
            }
            None => {
                let mut titles = vec![&row.title];
                titles.extend(from.titles.iter().filter(|t| **t != row.title));
                let mut found = None;
                for title in titles {
                    found = self
                        .adapter
                        .find_created_issue(title, &from.since)
                        .map_err(|c| github_error(&c))?;
                    if found.is_some() {
                        break;
                    }
                }
                match found {
                    Some(issue) => (issue, CreatedIssue::default()),
                    None => return self.create_row(row),
                }
            }
        };
        self.finish_new_issue(issue, row.parent, progress, Writes::default())
    }
}
