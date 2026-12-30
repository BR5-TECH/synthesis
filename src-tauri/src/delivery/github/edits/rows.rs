//! The writes of an accepted plan row (`MPR-map-plan-proposals.md` MPR-FR-YCHW,
//! MPR-FR-FBSH, MPR-FR-RTGH).
//!
//! A new issue goes through the same create path as `create_item`, with a Type
//! that the row names. A change to an issue runs the field edits of
//! `GDP-github-delivery-plan.md` one after the other, in the order of the
//! requirement, and stops at the first failure (GDP-FR-MSVS).

use super::*;
use crate::delivery::github::plan_fields::{
    description_keeping_release, with_hld, with_release, RELEASE_LABEL,
};
use crate::flow_validation::model::Priority;

/// MPR-FR-YCHW: the values of a new issue. Parent and milestone are numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewIssueRow {
    pub title: String,
    pub body: Option<String>,
    pub issue_type: Option<String>,
    pub milestone: Option<u64>,
    pub parent: Option<u64>,
    pub labels: Vec<String>,
    /// MPR-FR-ZSCK: the HLD line of the body (GDP-FR-XLST). Empty for none.
    pub hld: Vec<String>,
    /// MPR-FR-ZSCK: the `release:` label of a defect (GDP-FR-LXYJ).
    pub release: Option<String>,
    /// MPR-FR-ZSCK: written after the create (GDP-FR-JSPL).
    pub priority: Option<Priority>,
    /// MPR-FR-SKZQ, GDP-FR-RXUD: where a retry of the row starts, or `None`
    /// for a first attempt.
    pub resume: Option<CreateResume>,
    /// GDP-FR-LQWE, MPR-FR-CKKE: the issues that other rows of the proposal
    /// hold. A lookup for an issue of this row never takes one of them.
    pub taken: Vec<u64>,
}

/// MPR-FR-FBSH: the changed fields of a plan issue. A field that is `None` is
/// not changed. For `milestone` and `parent`, `Some(None)` removes the value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IssueChangeRow {
    pub number: u64,
    /// MPR-FR-RTGH: the `updated_at` of the issue at the proposal.
    pub base_updated_at: String,
    /// MPR-FR-RTGH: each changed field with its value at the proposal.
    pub before: Vec<(String, serde_json::Value)>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub issue_type: Option<String>,
    pub milestone: Option<Option<u64>>,
    pub parent: Option<Option<u64>>,
    pub labels_add: Vec<String>,
    pub labels_remove: Vec<String>,
    pub status: Option<String>,
    /// MPR-FR-ZSCK: `Some(None)` removes the release (GDP-FR-LXYJ).
    pub release: Option<Option<String>>,
    /// MPR-FR-ZSCK, GDP-FR-JSPL.
    pub priority: Option<Priority>,
    /// MPR-FR-ZSCK, GDP-FR-XLST: an empty list removes the HLD line.
    pub hld: Option<Vec<String>>,
    pub close: Option<CloseReason>,
    /// MPR-FR-SKZQ, GDP-FR-RXUD: the fields that an earlier attempt wrote.
    /// A retry does not write them again, and `base_updated_at` is then the
    /// `updated_at` after the last of them.
    pub fields_done: Vec<String>,
}

/// MPR-FR-CMLR: the values of a new milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewMilestoneRow {
    pub title: String,
    pub description: Option<String>,
    pub due: Option<String>,
    /// MPR-FR-ZSCK: the release line of the description (GDP-FR-LXYJ).
    pub release: Option<String>,
    /// MPR-FR-QMRT, GDP-FR-HWLN: where a retry of the row starts, or `None`
    /// for a first attempt.
    pub resume: Option<MilestoneResume>,
}

/// MPR-FR-QMRT, GDP-FR-HWLN: where a resumed create of a milestone starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MilestoneResume {
    /// The RFC 3339 instant from which a lookup takes a milestone that an
    /// earlier attempt made.
    pub since: String,
    /// The milestones that other rows of the proposal made or change. The
    /// lookup never takes one of them.
    pub taken: Vec<u64>,
}

/// MPR-FR-MMLS: the changed fields of a milestone. A field that is `None` is
/// not changed. For `due`, `Some(None)` removes the date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MilestoneChangeRow {
    pub number: u64,
    /// MPR-FR-MSTL: the `updated_at` of the milestone at the proposal.
    pub base_updated_at: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub due: Option<Option<String>>,
    /// MPR-FR-ZSCK: `Some(None)` removes the release line (GDP-FR-LXYJ).
    pub release: Option<Option<String>>,
    pub state: Option<MilestoneState>,
    /// MPR-FR-SKZQ, GDP-FR-RXUD: the fields that an earlier attempt wrote.
    /// A retry does not write them again, and `base_updated_at` is then the
    /// `updated_at` after the last of them.
    pub fields_done: Vec<String>,
}

/// FOR-FR-EWIO, FOR-FR-JWAH: the plan item of a task. Its Type is the
/// create Type of a task, and its parent and milestone come from its feature,
/// as `create_item` gives them (GDP-FR-UDOL).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewTaskRow {
    pub feature_id: String,
    pub title: String,
    pub body: String,
    /// The HLD line of the body (GDP-FR-XLST).
    pub hld: Vec<String>,
    /// GDP-FR-RXUD, GDP-FR-LQWE: where a second attempt starts.
    pub resume: Option<CreateResume>,
    /// GDP-FR-LQWE: the issues that a lookup never takes.
    pub taken: Vec<u64>,
}

/// One accepted row, ready to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowWrite {
    CreateTaskIssue(NewTaskRow),
    Create(NewIssueRow),
    /// GDP-FR-EBKS: the changes of an issue that becomes a plan item.
    Adopt(IssueChangeRow),
    Modify(IssueChangeRow),
    CreateMilestone(NewMilestoneRow),
    ModifyMilestone(MilestoneChangeRow),
}

/// What an applied row produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RowApplied {
    pub number: u64,
    /// The URL of a new issue.
    pub url: Option<String>,
    /// The fields that a change wrote, in the order they were written.
    pub fields: Vec<String>,
}

impl TrackerEdit<'_> {
    /// The repository spelling of the Type `name`, or `issue_type_unavailable`.
    pub(super) fn canonical_type(&self, name: &str) -> Result<String, DeliveryError> {
        let types = self.adapter.list_issue_types().map_err(|c| github_error(&c))?;
        types.into_iter().find(|t| t.eq_ignore_ascii_case(name.trim())).ok_or_else(|| {
            refusal(
                ERR_ISSUE_TYPE_UNAVAILABLE,
                "The repository does not offer the Type of the row.",
            )
        })
    }

    /// FOR-FR-EWIO: the issue row of a task.
    fn task_issue_row(&self, task: &NewTaskRow) -> Result<NewIssueRow, DeliveryError> {
        let (parent, milestone) = self.places(Some(&task.feature_id), None, None)?;
        Ok(NewIssueRow {
            title: task.title.clone(),
            body: Some(task.body.clone()),
            issue_type: self.create_type(IssueKind::Task)?,
            milestone,
            parent,
            labels: Vec::new(),
            hld: task.hld.clone(),
            release: None,
            priority: None,
            resume: task.resume.clone(),
            taken: task.taken.clone(),
        })
    }

    /// MPR-FR-YCHW: create the issue of a row and add it to the Project.
    pub(super) fn create_row(&mut self, row: &NewIssueRow) -> Result<(u64, String), DeliveryError> {
        let issue_type = row.issue_type.as_deref().map(|t| self.canonical_type(t)).transpose()?;
        // MPR-FR-ZSCK, GDP-FR-LXYJ: the release of a defect is its one
        // `release:` label. The label must exist (GDP-FR-ICDW).
        let mut wanted = row.labels.clone();
        if let Some(release) = row.release.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            wanted.push(format!("{RELEASE_LABEL}{release}"));
        }
        let labels = self.canonical_labels(&wanted)?;
        self.write_new_issue(
            NewIssue {
                title: row.title.clone(),
                // MPR-FR-ZSCK, GDP-FR-XLST: the HLD line is part of the body.
                body: with_hld(&row.body.clone().unwrap_or_default(), &row.hld),
                issue_type,
                milestone: row.milestone,
                labels,
            },
            row.parent,
        )
    }

    /// MPR-FR-CMLR: create the milestone of a row. A title that another milestone
    /// has refuses the row and writes nothing (GDP-FR-DTMT).
    fn create_milestone_row(
        &mut self,
        row: &NewMilestoneRow,
    ) -> Result<(u64, String), DeliveryError> {
        self.check_milestone_title(&row.title, None)?;
        let created = self
            .adapter
            .create_milestone(&NewMilestone {
                title: row.title.clone(),
                // MPR-FR-ZSCK, GDP-FR-LXYJ: the release line of the milestone.
                description: with_release(
                    &row.description.clone().unwrap_or_default(),
                    row.release.as_deref().map(str::trim).filter(|r| !r.is_empty()),
                ),
                due: row.due.clone(),
            })
            .map_err(|c| github_error(&c))?;
        let applied = (created.number, created.url.clone());
        self.read.replace_milestone(created);
        Ok(applied)
    }

    /// GDP-FR-HWLN, MPR-FR-QMRT: resume the create of a milestone row. A
    /// milestone with the exact title, made at `since` or later, and not taken
    /// by another row, is the one that an earlier attempt made: the row takes
    /// it and writes nothing. Where none is, the milestone is created.
    fn resume_create_milestone(
        &mut self,
        row: &NewMilestoneRow,
        from: &MilestoneResume,
        adopted: &mut bool,
    ) -> Result<(u64, String), DeliveryError> {
        let all = self.adapter.read_milestones().map_err(|c| github_error(&c))?;
        let found = all.into_iter().find(|m| {
            m.title == row.title
                && !m.created_at.is_empty()
                && m.created_at.as_str() >= from.since.as_str()
                && !from.taken.contains(&m.number)
        });
        match found {
            Some(made) => {
                let applied = (made.number, made.url.clone());
                self.read.replace_milestone(made);
                *adopted = true;
                Ok(applied)
            }
            None => self.create_milestone_row(row),
        }
    }

    /// MPR-FR-MMLS, MPR-FR-MSTL, MPR-FR-MCLS: apply the changed fields of a
    /// milestone. The checks come first, so a refusal writes nothing: the
    /// `updated_at` of the proposal, a title that another milestone has, and the
    /// open plan issues of a close. Then the title, the description, and the due
    /// date are written in one update, and the state last. `done` names the
    /// fields written, also where a later write fails.
    fn modify_milestone_row(
        &mut self,
        row: &MilestoneChangeRow,
        done: &mut Vec<String>,
    ) -> Result<(), DeliveryError> {
        let n = row.number;
        let item = PlanRef::Milestone(n);
        // GDP-FR-RXUD: a field that an earlier attempt wrote is not written
        // again.
        let open = |name: &str| !row.fields_done.iter().any(|f| f == name);
        let title = row.title.clone().filter(|_| open("title"));
        let description = row.description.clone().filter(|_| open("description"));
        let due = row.due.clone().filter(|_| open("due"));
        let release = row.release.clone().filter(|_| open("release"));
        let state = row.state.filter(|_| open("state"));
        self.check_fresh(item, &row.base_updated_at)?;
        // GDP-FR-LXYJ: a new description keeps the release line of the
        // milestone, and a release change sets that line (MPR-FR-ZSCK).
        let text = match (&description, &release) {
            (None, None) => None,
            _ => {
                let current =
                    self.read.milestone(n).map(|m| m.description.clone()).unwrap_or_default();
                let base = match &description {
                    Some(d) => description_keeping_release(&current, d),
                    None => current,
                };
                Some(match &release {
                    Some(r) => with_release(&base, r.as_deref().map(str::trim)),
                    None => base,
                })
            }
        };
        if let Some(title) = &title {
            self.check_milestone_title(title, Some(n))?;
        }
        if state == Some(MilestoneState::Closed) {
            self.check_no_open_plan_issues(n)?;
        }
        let fields = MilestoneChange { title: title.clone(), description: text, due: due.clone() };
        let mut writes = Writes::default();
        let result = (|| {
            if fields != MilestoneChange::default() {
                writes.run(self.adapter.update_milestone(n, &fields))?;
                for (name, set) in [
                    ("title", title.is_some()),
                    ("description", description.is_some()),
                    ("due", due.is_some()),
                    ("release", release.is_some()),
                ] {
                    if set {
                        done.push(name.to_string());
                    }
                }
            }
            match state {
                Some(MilestoneState::Closed) => writes.run(self.adapter.close_milestone(n))?,
                Some(MilestoneState::Open) => writes.run(self.adapter.reopen_milestone(n))?,
                None => return Ok(()),
            }
            done.push("state".to_string());
            Ok(())
        })();
        self.refresh(&[item]);
        result
    }

    /// MPR-FR-FBSH: write the Type of an issue.
    fn set_type_of(
        &mut self,
        number: u64,
        issue_type: &str,
        updated_at: &str,
    ) -> Result<(), DeliveryError> {
        let issue = PlanRef::Issue(number);
        self.check_fresh(issue, updated_at)?;
        let name = self.canonical_type(issue_type)?;
        self.with_refresh(&[issue], |e, w| {
            w.run(e.adapter.update_issue(
                number,
                &IssueChange { issue_type: Some(name), ..Default::default() },
            ))
        })
    }

    /// Run one field edit of a change. The first edit names the `updated_at` of
    /// the proposal. A later edit names the value that the cache took after the
    /// edit before it. A failure after a write is `partial_edit`.
    fn run_field(
        &mut self,
        row: &IssueChangeRow,
        done: &mut Vec<String>,
        field: &str,
        edit: impl FnOnce(&mut Self, &str) -> Result<(), DeliveryError>,
    ) -> Result<(), DeliveryError> {
        // GDP-FR-RXUD: a resume does not write a field again.
        if row.fields_done.iter().any(|f| f == field) {
            return Ok(());
        }
        let stamp = if done.is_empty() {
            row.base_updated_at.clone()
        } else {
            self.read.issue(row.number).map(|i| i.updated_at.clone()).unwrap_or_default()
        };
        match edit(self, &stamp) {
            Ok(()) => {
                done.push(field.to_string());
                Ok(())
            }
            Err(error) if done.is_empty() || error.code == ERR_PARTIAL_EDIT => Err(error),
            Err(error) => {
                let mut partial = refusal(
                    ERR_PARTIAL_EDIT,
                    &format!(
                        "The change stopped after {} of its fields: {}",
                        done.len(),
                        error.message
                    ),
                );
                // GDP-FR-MSVS, MPR-FR-MKZB: the code of the error that stopped it.
                partial.set_cause(error.cause().unwrap_or(&error.code).to_string());
                Err(partial)
            }
        }
    }

    /// MPR-FR-FBSH: apply each changed field in the order title, body, Type,
    /// milestone, parent, labels, Status, close. `done` names the fields
    /// written, also where a later field fails.
    pub(super) fn modify_row(
        &mut self,
        row: &IssueChangeRow,
        done: &mut Vec<String>,
    ) -> Result<(), DeliveryError> {
        let id = issue_id(row.number);
        let n = row.number;
        let row = &IssueChangeRow { base_updated_at: self.check_row(row)?, ..row.clone() };
        if let Some(title) = &row.title {
            self.run_field(row, done, "title", |e, at| {
                e.apply(&GithubDeliveryEdit::Rename {
                    item_id: id.clone(),
                    name: title.clone(),
                    updated_at: at.to_string(),
                })
                .map(|_| ())
            })?;
        }
        if let Some(body) = &row.body {
            self.run_field(row, done, "body", |e, at| {
                e.apply(&GithubDeliveryEdit::SetDescription {
                    item_id: id.clone(),
                    description: body.clone(),
                    updated_at: at.to_string(),
                })
                .map(|_| ())
            })?;
        }
        if let Some(issue_type) = &row.issue_type {
            self.run_field(row, done, "type", |e, at| e.set_type_of(n, issue_type, at))?;
        }
        if let Some(milestone) = row.milestone {
            self.run_field(row, done, "milestone", |e, at| {
                e.set_milestone_of(&id, milestone.map(milestone_id).as_deref(), at)
            })?;
        }
        if let Some(parent) = row.parent {
            self.run_field(row, done, "parent", |e, at| {
                e.set_parent_of(&id, parent.map(issue_id).as_deref(), at)
            })?;
        }
        if !row.labels_add.is_empty() || !row.labels_remove.is_empty() {
            self.run_field(row, done, "labels", |e, at| {
                e.set_labels(&id, &row.labels_add, &row.labels_remove, at)
            })?;
        }
        if let Some(status) = &row.status {
            self.run_field(row, done, "status", |e, at| e.set_status(&id, status, at))?;
        }
        // MPR-FR-ZSCK: the plan fields, through the edits of GDP-FR-LXYJ,
        // GDP-FR-JSPL, and GDP-FR-XLST.
        if let Some(release) = &row.release {
            self.run_field(row, done, "release", |e, at| {
                e.set_release(&id, release.as_deref(), at)
            })?;
        }
        if let Some(priority) = row.priority {
            self.run_field(row, done, "priority", |e, at| e.set_priority(&id, priority, at))?;
        }
        if let Some(hld) = &row.hld {
            self.run_field(row, done, "hld", |e, at| e.set_hld(&id, hld, at))?;
        }
        if let Some(reason) = row.close {
            self.run_field(row, done, "close", |e, at| e.close_item(&id, reason, at))?;
        }
        Ok(())
    }
}

/// MPR-FR-YCHW, MPR-FR-FBSH, MPR-FR-SGYA: write one accepted row for the target.
/// The call takes the turn of the edit queue (GDP-FR-IRDD), and it stores the
/// read cache where the row changed it (GDP-FR-VNNU). On a failure, the writes
/// that were made stay on GitHub, and the cache holds them.
pub(crate) fn apply_row<R: Runtime>(
    app: &AppHandle<R>,
    target: &GithubTarget,
    write: &RowWrite,
) -> Result<RowApplied, DeliveryError> {
    let state = app.project_store::<GithubDeliveryState>();
    let _turn = state.edits.enter();
    let store = machine_store(app)?;
    let mut read = match cached(app, target)? {
        Some(read) => read,
        None => shared_read(app, target)?,
    };
    let overlay = read_delivery_overlay(app, buffer_of(app), &store, &target.project_node_id)?;
    let plan = build_plan(&read, &target.settings, &overlay, &target.statuses);
    let adapter = connect(app)?;
    let before = read.clone();
    let mut edit = TrackerEdit {
        adapter: adapter.as_ref(),
        project_id: &target.project_node_id,
        settings: &target.settings,
        read: &mut read,
        plan: &plan,
        seen: None,
    };
    // GDP-FR-HWLN: a resumed milestone create took a milestone that exists.
    let mut adopted = false;
    let result = match write {
        RowWrite::CreateTaskIssue(task) => edit.task_issue_row(task).and_then(|row| {
            edit.adapter.exclude_from_lookup(&row.taken);
            let created = match &row.resume {
                Some(from) => edit.resume_create(&row, from),
                None => edit.create_row(&row),
            };
            created.map(|(number, url)| RowApplied { number, url: Some(url), fields: Vec::new() })
        }),
        RowWrite::Create(row) => {
            edit.adapter.exclude_from_lookup(&row.taken);
            let created = match &row.resume {
                Some(from) => edit.resume_create(row, from),
                None => edit.create_row(row),
            };
            // MPR-FR-ZSCK, GDP-FR-JSPL: the priority of the new issue. A failure
            // names the issue, so a retry does not make it twice.
            let created = match (created, row.priority) {
                (Ok((number, url)), Some(priority)) => edit
                    .write_priority(number, priority)
                    .map(|()| (number, url.clone()))
                    .map_err(|mut e| {
                        let node_id =
                            edit.read.issue(number).map(|i| i.node_id.clone()).unwrap_or_default();
                        e.set_partial(PartialWrite {
                            issue: Some(CreatedIssue {
                                number,
                                url,
                                node_id,
                                project_item: true,
                                parent: true,
                            }),
                            ..Default::default()
                        });
                        e
                    }),
                (created, _) => created,
            };
            created.map(|(number, url)| RowApplied { number, url: Some(url), fields: Vec::new() })
        }
        RowWrite::Adopt(row) => {
            let adoption = super::adopt::Adoption {
                adapter: adapter.as_ref(),
                target,
                overlay: &overlay,
                plan: &plan,
            };
            adoption.run(edit.read, row)
        }
        RowWrite::CreateMilestone(row) => {
            let created = match &row.resume {
                Some(from) => edit.resume_create_milestone(row, from, &mut adopted),
                None => edit.create_milestone_row(row),
            };
            created.map(|(number, url)| RowApplied { number, url: Some(url), fields: Vec::new() })
        }
        RowWrite::ModifyMilestone(row) => {
            let mut done = Vec::new();
            let result = edit.modify_milestone_row(row, &mut done);
            // GDP-FR-WIJB: every field written so far, over all attempts.
            let mut fields = row.fields_done.clone();
            fields.extend(done.iter().cloned());
            let milestone = edit.read.milestone(row.number);
            match result {
                Ok(()) => Ok(RowApplied {
                    number: row.number,
                    url: milestone.map(|m| m.url.clone()),
                    fields,
                }),
                Err(mut error) if !done.is_empty() => {
                    error.set_partial(PartialWrite {
                        issue: None,
                        updated_at_after: milestone.map(|m| m.updated_at.clone()),
                        fields_done: fields,
                    });
                    Err(error)
                }
                Err(error) => Err(error),
            }
        }
        RowWrite::Modify(row) => {
            let mut done = Vec::new();
            let result = edit.modify_row(row, &mut done);
            // GDP-FR-WIJB: every field written so far, over all attempts.
            let mut fields = row.fields_done.clone();
            fields.extend(done.iter().cloned());
            match result {
                Ok(()) => Ok(RowApplied { number: row.number, url: None, fields }),
                Err(mut error) if !done.is_empty() => {
                    error.set_partial(PartialWrite {
                        issue: None,
                        updated_at_after: edit.read.issue(row.number).map(|i| i.updated_at.clone()),
                        fields_done: fields,
                    });
                    Err(error)
                }
                Err(error) => Err(error),
            }
        }
    };
    // GDP-FR-VNNU: a cache that cannot be stored is logged. The result of the
    // writes still goes back, so a row keeps the issue it made.
    if read != before {
        if let Err(e) = store_edit(app, target, &read) {
            log(
                app,
                LogLevel::Warn,
                "plan row cache not stored",
                crate::log_fields! { "code" => e.code },
            );
        }
    }
    if let RowWrite::Create(row) = write {
        log(
            app,
            LogLevel::Info,
            "plan row create written",
            crate::log_fields! {
                "resumed" => row.resume.is_some(),
                "known_issue" => row.resume.as_ref().is_some_and(|r| r.issue.is_some()),
                "number" => result.as_ref().map(|r| r.number).unwrap_or(0),
                "code" => result.as_ref().err().map(|e| e.code.clone()).unwrap_or_default(),
            },
        );
    }
    if let RowWrite::Adopt(row) = write {
        log(
            app,
            LogLevel::Info,
            "plan row ticket taken",
            crate::log_fields! {
                "number" => row.number,
                "resumed" => !row.fields_done.is_empty(),
                "fields" => result.as_ref().map(|r| r.fields.len()).unwrap_or(0),
                "code" => result.as_ref().err().map(|e| e.code.clone()).unwrap_or_default(),
            },
        );
    }
    // GDP-FR-HWLN, GDP-FR-QHQR: a milestone create, and whether a retry took
    // the milestone of an earlier attempt. No title is logged.
    if let RowWrite::CreateMilestone(row) = write {
        log(
            app,
            LogLevel::Info,
            "plan row milestone create written",
            crate::log_fields! {
                "resumed" => row.resume.is_some(),
                "adopted" => adopted,
                "number" => result.as_ref().map(|r| r.number).unwrap_or(0),
                "code" => result.as_ref().err().map(|e| e.code.clone()).unwrap_or_default(),
            },
        );
    }
    result
}
