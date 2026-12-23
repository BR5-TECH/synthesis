//! The tracker edits `set_assignees` and `create_label`, and the dependency
//! check of a `blocks` edge (`GDP-github-delivery-plan.md` GDP-FR-OWYX,
//! GDP-FR-IPZP, GDP-FR-YCGM).

use super::*;

/// GDP-FR-IPZP: GitHub takes a label name of 50 characters at most.
const LABEL_NAME_MAX: usize = 50;

impl TrackerEdit<'_> {
    /// GDP-FR-OWYX: add and remove assignees of an issue. GitHub ignores the
    /// change in silence where the user has no push access, or where a login
    /// cannot be assigned, so the issue that is read after the write decides.
    pub(super) fn set_assignees(
        &mut self,
        item_id: &str,
        add: &[String],
        remove: &[String],
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let n = self.issue_number(item_id)?;
        let issue = PlanRef::Issue(n);
        self.check_fresh(issue, updated_at)?;
        let held = |e: &Self, login: &String| {
            e.read
                .issue(n)
                .is_some_and(|i| i.assignees.iter().any(|a| a.eq_ignore_ascii_case(login)))
        };
        let removals: Vec<String> = remove.iter().filter(|l| held(self, l)).cloned().collect();
        let additions: Vec<String> = add.iter().filter(|l| !held(self, l)).cloned().collect();
        if removals.is_empty() && additions.is_empty() {
            return Ok(());
        }
        let mut writes = Writes::default();
        let result = (|| {
            if !removals.is_empty() {
                writes.run(self.adapter.remove_assignees(n, &removals))?;
            }
            if !additions.is_empty() {
                writes.run(self.adapter.add_assignees(n, &additions))?;
            }
            Ok(())
        })();
        // Not `refresh`: a read that fails here must not read as a refusal.
        let fresh = self.adapter.read_issue(n);
        let known = matches!(fresh, Ok(Some(_)));
        if let Ok(Some(fresh)) = fresh {
            self.read.replace_issue(fresh);
        }
        result?;
        let ignored =
            additions.iter().any(|l| !held(self, l)) || removals.iter().any(|l| held(self, l));
        if known && ignored {
            return Err(refusal(
                ERR_ASSIGNEE_REFUSED,
                "GitHub did not change the assignees. The token needs push access, and each person \
                 needs access to the repository.",
            ));
        }
        Ok(())
    }

    /// GDP-FR-IPZP: create a label in the repository and add it to an issue. A
    /// label that exists already is used as it is.
    pub(super) fn create_label(
        &mut self,
        item_id: &str,
        name: &str,
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let n = self.issue_number(item_id)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > LABEL_NAME_MAX {
            return Err(refusal(ERR_LABEL_INVALID, "A label name has 1 to 50 characters."));
        }
        self.check_fresh(PlanRef::Issue(n), updated_at)?;
        let known = self.adapter.list_labels().map_err(|c| github_error(&c))?;
        let existing = known.into_iter().find(|k| k.eq_ignore_ascii_case(name));
        self.with_refresh(&[PlanRef::Issue(n)], |e, w| {
            let label = match existing {
                Some(label) => label,
                None => {
                    w.run(e.adapter.create_label(name))?;
                    name.to_string()
                }
            };
            w.run(e.adapter.add_labels(n, &[label]))
        })
    }

    /// GDP-FR-YCGM: refuse a `blocks` edge that joins an item to itself, to a
    /// container of it, or to an item in it, or that closes a cycle. The plan
    /// would leave such an edge out (GDP-FR-SYSZ), so the author would see no
    /// effect of the write.
    pub(super) fn check_dependency(&self, from: &str, to: &str) -> Result<(), DeliveryError> {
        let refuse = |message: &str| Err(refusal(ERR_DEPENDENCY_REFUSED, message));
        if from == to {
            return refuse("An item cannot block itself.");
        }
        let hierarchy = Hierarchy::new(&self.plan.document.items);
        if hierarchy.is_ancestor(from, to) || hierarchy.is_ancestor(to, from) {
            return refuse("An item cannot block an item that holds it, or an item in it.");
        }
        // Everything that `to` blocks, directly or through other items.
        let mut reached = vec![to];
        let mut at = 0;
        while let Some(id) = reached.get(at).copied() {
            at += 1;
            for edge in &self.plan.document.edges {
                if edge.edge_type != EdgeType::Blocks || edge.from != id {
                    continue;
                }
                if edge.to == from {
                    return refuse(
                        "This would make a cycle: the two items would block each other.",
                    );
                }
                if !reached.contains(&edge.to.as_str()) {
                    reached.push(&edge.to);
                }
            }
        }
        Ok(())
    }
}
