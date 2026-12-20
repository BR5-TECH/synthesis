//! The tracker edits of the plan fields that GitHub keeps in text and in
//! labels: `set_hld`, `set_release`, and `set_priority`
//! (`GDP-github-delivery-plan.md` GDP-FR-XLST, GDP-FR-LXYJ, GDP-FR-JSPL), and
//! the rule that `set_description` keeps those lines.
//!
//! Each edit follows the rules of the other tracker edits: it reads the item
//! and refuses a changed one (GDP-FR-GBDF), writes through the tracker adapter,
//! reads the item again, and stops at the first failed write (GDP-FR-MSVS).

use super::*;
use crate::delivery::github::plan_fields::{
    description_keeping_hld, description_keeping_release, has_prefix, with_hld, with_release,
    PRIORITY_LABEL, RELEASE_LABEL,
};
use crate::flow_validation::field_rules::hld_entry_ok;
use crate::flow_validation::model::Priority;

fn priority_unavailable(priority: Priority) -> DeliveryError {
    refusal(
        ERR_PRIORITY_UNAVAILABLE,
        &format!(
            "The Project has no Priority option \"{0}\", and the repository has no label \
             \"{PRIORITY_LABEL}{0}\". Nothing was sent.",
            priority.as_str()
        ),
    )
}

impl TrackerEdit<'_> {
    /// The kind of the plan item `id`.
    fn kind_of(&self, id: &str) -> Option<Kind> {
        self.plan.document.items.iter().find(|i| i.id == id).map(|i| i.kind)
    }

    /// GDP-FR-XLST, GDP-FR-LXYJ: the text that a `set_description` edit
    /// writes. It keeps the HLD line of an issue body and the release line of
    /// a milestone description. The cache holds the item as `check_fresh` read
    /// it.
    pub(super) fn description_keeping_fields(&self, item: PlanRef, description: &str) -> String {
        match item {
            PlanRef::Issue(n) => match self.read.issue(n) {
                Some(issue) => description_keeping_hld(&issue.body, description),
                None => description.to_string(),
            },
            PlanRef::Milestone(m) => match self.read.milestone(m) {
                Some(found) => description_keeping_release(&found.description, description),
                None => description.to_string(),
            },
        }
    }

    /// Replace the labels of issue `n` that start with `prefix` by `label`,
    /// or remove them all where `label` is `None`. The labels are read from
    /// the tracker now. A label that the issue holds already is not added.
    fn relabel(
        &mut self,
        n: u64,
        prefix: &str,
        label: Option<String>,
    ) -> Result<(), DeliveryError> {
        let current = self
            .adapter
            .read_issue_detail(n, self.project_id)
            .map_err(|c| github_error(&c))?
            .ok_or_else(not_found)?
            .labels;
        let wanted = |l: &String| label.as_ref().is_some_and(|w| w.eq_ignore_ascii_case(l));
        let removals: Vec<String> =
            current.iter().filter(|l| has_prefix(l, prefix) && !wanted(l)).cloned().collect();
        let add = label.filter(|w| !current.iter().any(|l| l.eq_ignore_ascii_case(w)));
        if removals.is_empty() && add.is_none() {
            return Ok(());
        }
        self.with_refresh(&[PlanRef::Issue(n)], |e, w| {
            for old in &removals {
                w.run(e.adapter.remove_label(n, old))?;
            }
            if let Some(new) = &add {
                w.run(e.adapter.add_labels(n, std::slice::from_ref(new)))?;
            }
            Ok(())
        })
    }

    /// GDP-FR-XLST: write the HLD line of an issue. A milestone carries no
    /// citation (FGV-FR-MZIA). An entry that FGV-FR-PHDV refuses, and a
    /// repeat, is not written.
    pub(super) fn set_hld(
        &mut self,
        item_id: &str,
        hld: &[String],
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let PlanRef::Issue(n) = self.item(item_id)? else { return Err(kind_unsupported()) };
        let mut ids: Vec<String> = Vec::new();
        for entry in hld.iter().map(|h| h.trim()) {
            if hld_entry_ok(entry) && !ids.iter().any(|i| i == entry) {
                ids.push(entry.to_string());
            }
        }
        self.check_fresh(PlanRef::Issue(n), updated_at)?;
        let body = self.read.issue(n).map(|i| i.body.clone()).ok_or_else(not_found)?;
        let new_body = with_hld(&body, &ids);
        if new_body == body {
            return Ok(());
        }
        self.with_refresh(&[PlanRef::Issue(n)], |e, w| {
            w.run(
                e.adapter
                    .update_issue(n, &IssueChange { body: Some(new_body), ..Default::default() }),
            )
        })
    }

    /// GDP-FR-LXYJ: write the release of a milestone as its release line, or
    /// of a defect as its one `release:` label. Another kind carries no
    /// release (FGV-FR-MZIA). An empty name removes the release.
    pub(super) fn set_release(
        &mut self,
        item_id: &str,
        release: Option<&str>,
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let item = self.item(item_id)?;
        let release = release.map(str::trim).filter(|r| !r.is_empty());
        match item {
            PlanRef::Milestone(m) => {
                self.check_fresh(item, updated_at)?;
                let current =
                    self.read.milestone(m).map(|x| x.description.clone()).ok_or_else(not_found)?;
                let description = with_release(&current, release);
                if description == current {
                    return Ok(());
                }
                self.with_refresh(&[item], |e, w| {
                    w.run(e.adapter.update_milestone(
                        m,
                        &MilestoneChange { description: Some(description), ..Default::default() },
                    ))
                })
            }
            PlanRef::Issue(n) => {
                if self.kind_of(item_id) != Some(Kind::Defect) {
                    return Err(kind_unsupported());
                }
                self.check_fresh(item, updated_at)?;
                // GDP-FR-ICDW: the label must exist; no label is created.
                let label = match release {
                    Some(name) => self.canonical_labels(&[format!("{RELEASE_LABEL}{name}")])?.pop(),
                    None => None,
                };
                self.relabel(n, RELEASE_LABEL, label)
            }
        }
    }

    /// GDP-FR-JSPL: set the `Priority` option of an issue where the Project
    /// has that option, else its one `priority:` label. A milestone and an
    /// epic carry no priority (FGV-FR-MZIA).
    pub(super) fn set_priority(
        &mut self,
        item_id: &str,
        priority: Priority,
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let PlanRef::Issue(n) = self.item(item_id)? else { return Err(kind_unsupported()) };
        if self.kind_of(item_id) == Some(Kind::Epic) {
            return Err(kind_unsupported());
        }
        self.check_fresh(PlanRef::Issue(n), updated_at)?;
        self.write_priority(n, priority)
    }

    /// GDP-FR-JSPL: the write of `set_priority` for issue `n`, after its
    /// checks. A new issue of a plan row takes its priority here
    /// (MPR-FR-ZSCK), before the plan holds it as an item.
    pub(crate) fn write_priority(
        &mut self,
        n: u64,
        priority: Priority,
    ) -> Result<(), DeliveryError> {
        let field =
            self.adapter.read_priority_field(self.project_id).map_err(|c| github_error(&c))?;
        // The cache takes the field as read, so the plan reads the option.
        self.read.project.priority_field = field.clone();
        let option = field.as_ref().and_then(|f| {
            f.options.iter().find(|o| o.name.trim().eq_ignore_ascii_case(priority.as_str()))
        });
        if let (Some(field), Some(option)) = (field.as_ref(), option) {
            let project_item = self.read.item_id_of(n).map(str::to_string).ok_or_else(not_found)?;
            let mut writes = Writes::default();
            writes.run(self.adapter.set_project_status(
                self.project_id,
                &project_item,
                &field.field_id,
                &option.id,
            ))?;
            self.read.set_priority(n, Some(option.name.clone()));
            self.refresh(&[PlanRef::Issue(n)]);
            return Ok(());
        }
        let wanted = format!("{PRIORITY_LABEL}{}", priority.as_str());
        let labels = self.adapter.list_labels().map_err(|c| github_error(&c))?;
        let label = labels
            .into_iter()
            .find(|l| l.trim().eq_ignore_ascii_case(&wanted))
            .ok_or_else(|| priority_unavailable(priority))?;
        self.relabel(n, PRIORITY_LABEL, Some(label))
    }
}
