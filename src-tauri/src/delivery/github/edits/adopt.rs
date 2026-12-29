//! GDP-FR-EBKS, GDP-FR-SECQ, GDP-FR-AURA: an issue of the repository becomes a
//! plan item with the values of a plan row (`MPR-map-plan-proposals.md`
//! MPR-FR-XTPU).
//!
//! The issue goes into the Project first, and then takes its Type, because the
//! plan holds an issue only where its Type maps to a kind. The plan is then read
//! again from the cache, and each other changed field is an edit of a plan item.

use super::rows::RowApplied;
use super::*;

/// GDP-FR-SECQ: the ticket closed after the proposal.
pub const ERR_TICKET_CLOSED: &str = "ticket_closed";

/// What an adoption works with. `plan` is the plan as `read` gives it.
pub(super) struct Adoption<'a> {
    pub adapter: &'a dyn TrackerAdapter,
    pub target: &'a GithubTarget,
    pub overlay: &'a DeliveryOverlay,
    pub plan: &'a BuiltPlan,
}

impl Adoption<'_> {
    fn edit<'e>(&'e self, read: &'e mut TrackerRead, plan: &'e BuiltPlan) -> TrackerEdit<'e> {
        TrackerEdit {
            adapter: self.adapter,
            project_id: &self.target.project_node_id,
            settings: &self.target.settings,
            read,
            plan,
            seen: None,
        }
    }

    /// Adopt the issue of `row`. `row.before` holds the values that must still be
    /// there. A failure after a write carries the partial result (GDP-FR-AURA).
    pub(super) fn run(
        &self,
        read: &mut TrackerRead,
        row: &IssueChangeRow,
    ) -> Result<RowApplied, DeliveryError> {
        let mut done = Vec::new();
        let mut placed: Option<CreatedIssue> = None;
        let result = self.steps(read, row, &mut placed, &mut done);
        // GDP-FR-WIJB: every field written so far, over all attempts.
        let mut fields = row.fields_done.clone();
        fields.extend(done);
        match result {
            Ok(url) => Ok(RowApplied { number: row.number, url: Some(url), fields }),
            Err(mut error) => {
                if placed.is_some() {
                    let after = read.issue(row.number).map(|i| i.updated_at.clone());
                    error.set_partial(PartialWrite {
                        issue: placed,
                        updated_at_after: after.filter(|_| !fields.is_empty()),
                        fields_done: fields,
                    });
                }
                Err(error)
            }
        }
    }

    fn steps(
        &self,
        read: &mut TrackerRead,
        row: &IssueChangeRow,
        placed: &mut Option<CreatedIssue>,
        done: &mut Vec<String>,
    ) -> Result<String, DeliveryError> {
        let n = row.number;
        let issue =
            self.adapter.read_issue(n).map_err(|c| github_error(&c))?.ok_or_else(not_found)?;
        if !read.repository.is(&issue.owner, &issue.repo) {
            return Err(not_found());
        }
        if issue.state != "open" {
            return Err(refusal(ERR_TICKET_CLOSED, "The ticket was closed on GitHub."));
        }
        // GDP-FR-SECQ: each check comes before the first write.
        let new_type =
            row.issue_type.as_ref().filter(|_| !row.fields_done.iter().any(|f| f == "type"));
        let mut edit = self.edit(read, self.plan);
        let new_type = new_type.map(|t| edit.canonical_type(t)).transpose()?;
        let type_after = new_type.as_deref().or(issue.issue_type.as_deref());
        if !matches!(self.target.settings.map_type(type_after), TypeMapping::Kind(_)) {
            return Err(refusal(
                ERR_TYPE_UNMAPPED,
                "The Type of the ticket maps to no kind of the plan.",
            ));
        }
        edit.check_row(row)?;
        let url = issue.url.clone();
        let mark = CreatedIssue {
            number: n,
            url: url.clone(),
            node_id: issue.node_id.clone(),
            project_item: true,
            parent: true,
        };
        if edit.read.item_id_of(n).is_none() {
            let item = self
                .adapter
                .add_project_item(&self.target.project_node_id, &issue.node_id)
                .map_err(|c| github_error(&c))?;
            edit.read.push_issue(item, issue.clone());
            *placed = Some(mark.clone());
        }
        if let Some(name) = new_type.filter(|t| issue.issue_type.as_ref() != Some(t)) {
            let change = IssueChange { issue_type: Some(name), ..Default::default() };
            self.adapter.update_issue(n, &change).map_err(|c| github_error(&c))?;
            done.push("type".to_string());
            *placed = Some(mark.clone());
            edit.refresh(&[PlanRef::Issue(n)]);
        }
        let plan = build_plan(read, &self.target.settings, self.overlay, &self.target.statuses);
        let mut rest = row.clone();
        rest.fields_done.extend(done.iter().cloned());
        rest.issue_type = None;
        let result = self.edit(read, &plan).modify_row(&rest, done);
        if !done.is_empty() {
            *placed = Some(mark);
        }
        result.map(|()| url)
    }
}
