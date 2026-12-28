//! FOR-FR-NVRM to FOR-FR-YVYL: `create_feature_tasks`. One action of the
//! author makes the tasks of all unpublished change requests of a feature,
//! sets their order, and approves them.
//!
//! The Factory state keeps what each step made (FOR-FR-JWAH), so the same call
//! again continues after a failure and makes no second task. The approval is
//! the last step, because an approved task can start at once (FOR-FR-FDHE).

use std::collections::{HashMap, HashSet};

use tauri::{AppHandle, Runtime};

use crate::delivery::github::edits::{apply_row, CreateResume, CreatedIssue, NewTaskRow, RowWrite};
use crate::delivery::github::plan::{issue_id, parse_item_id, PlanRef};
use crate::delivery::DeliveryError;
use crate::factory::error::{
    ERR_DELIVERED_OUTSIDE, ERR_NOTHING_TO_CREATE, ERR_NOT_A_FEATURE, ERR_ORDER_CYCLE,
    ERR_UNKNOWN_DRAFT, ERR_WAITS_FOR_LEFT_OUT,
};
use crate::factory::hld::ChangeRequestRef;
use crate::factory::FactoryError;
use crate::flow_validation::model::{EdgeType, Item, Kind};
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::model::{
    ApprovalState, ChangeRequestOrder, FeatureTask, FeatureTasksAnswer, FeatureTasksError,
    QueueStep,
};
use super::oplog::Op;
use super::ops_items::link_draft;
use super::plan::{Plan, PlanSource};
use super::queue_change::{apply_change, write_change, write_flow};
use super::ready::approve_at_and_mark;
use super::snapshot::Snapshot;
use super::store::{update, FactoryHome, UnpublishedChangeRequest};

/// The arguments of `create_feature_tasks`.
#[derive(Clone, Copy)]
pub struct CreateTasks<'a> {
    pub feature_id: &'a str,
    pub plan_revision: &'a str,
    /// The order that the author confirmed. A change request with no entry
    /// keeps its stored order.
    pub order: &'a [ChangeRequestOrder],
    /// FOR-FR-IKPU: the drafts that a Go covers. `None` takes each change
    /// request of the feature.
    pub only: Option<&'a HashSet<String>>,
    pub approve: bool,
}

/// A failure of one step, with the change request that it is about. Boxed, so
/// the steps return a small value.
type StepError = Box<(FactoryError, Option<String>)>;

/// A failure that is about no one change request.
fn step(error: FactoryError) -> StepError {
    Box::new((error, None))
}

fn unknown_draft() -> FactoryError {
    FactoryError::new(ERR_UNKNOWN_DRAFT, "This draft is not a change request of this feature.")
}

/// FOR-FR-NVRM, FOR-FR-LLEM: the change requests of the feature with the order
/// that `order` gives, each one after the ones that it waits for. An id that
/// names no change request, and no task or defect of the plan, is left out.
pub(super) fn ordered(
    set: Vec<UnpublishedChangeRequest>,
    order: &[ChangeRequestOrder],
    snapshot: &Snapshot,
) -> Result<Vec<UnpublishedChangeRequest>, FactoryError> {
    let ids: HashSet<String> = set.iter().map(|u| u.draft_id.clone()).collect();
    if order.iter().any(|o| !ids.contains(&o.draft_id)) {
        return Err(unknown_draft());
    }
    let mut left: Vec<UnpublishedChangeRequest> = set
        .into_iter()
        .map(|mut u| {
            if let Some(given) = order.iter().find(|o| o.draft_id == u.draft_id) {
                u.after = given.after.clone();
            }
            let mut seen = HashSet::new();
            let (own, plan_item) = (u.draft_id.clone(), u.item_id.clone());
            u.after = snapshot.resolved(&u.after, &ids);
            u.after.retain(|id| {
                *id != own && Some(id) != plan_item.as_ref() && seen.insert(id.clone())
            });
            u
        })
        .collect();
    let mut out: Vec<UnpublishedChangeRequest> = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let next = left.iter().position(|u| {
            u.after.iter().all(|id| !ids.contains(id) || out.iter().any(|d| d.draft_id == *id))
        });
        match next {
            Some(at) => out.push(left.remove(at)),
            None => {
                return Err(FactoryError::new(
                    ERR_ORDER_CYCLE,
                    "The change requests wait for each other.",
                ));
            }
        }
    }
    Ok(out)
}

/// FOR-FR-WKUE, FOR-FR-NVRM: the change request `id` waits for one that gets no
/// task now.
pub(super) fn waits_for_left_out(id: &str) -> FactoryError {
    FactoryError {
        key: Some(id.to_string()),
        ..FactoryError::new(
            ERR_WAITS_FOR_LEFT_OUT,
            "A change request waits for one that has no task and is not part of this action.",
        )
    }
}

/// FOR-FR-LLEM: the `blocks` edges that the order asks for and that the plan
/// does not hold. Pure.
fn missing_edges(set: &[UnpublishedChangeRequest], plan: &Plan) -> Vec<QueueStep> {
    let plan_items: HashMap<&str, &str> =
        set.iter().filter_map(|u| Some((u.draft_id.as_str(), u.item_id.as_deref()?))).collect();
    let mut steps = Vec::new();
    for change in set {
        let Some(to) = change.item_id.as_deref() else { continue };
        for id in &change.after {
            let from = plan_items.get(id.as_str()).copied().unwrap_or(id.as_str());
            let held = plan
                .document
                .edges
                .iter()
                .any(|e| e.edge_type == EdgeType::Blocks && e.from == from && e.to == to);
            if !held && plan.item(from).is_some() {
                steps.push(QueueStep::AddEdge { from: from.to_string(), to: to.to_string() });
            }
        }
    }
    steps
}

/// FOR-FR-JWAH: change the record of one change request.
fn record(
    home: &FactoryHome,
    draft_id: &str,
    change: impl FnOnce(&mut UnpublishedChangeRequest),
) -> Result<(), FactoryError> {
    update(home, |state| {
        if let Some(u) = state.unpublished.iter_mut().find(|u| u.draft_id == draft_id) {
            change(u);
        }
        Ok(())
    })
}

/// GDP-FR-LQWE: the instant of a first attempt, less the margin for the clock
/// of this machine.
fn attempt_instant() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    crate::notes::format_rfc3339_utc(now - crate::delivery::github::http::retry::CLOCK_MARGIN_SECS)
}

/// One run of the action.
struct Action<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &'a dyn FactoryEffects<R>,
    feature_id: &'a str,
    home: &'a FactoryHome,
    set: Vec<UnpublishedChangeRequest>,
}

impl<R: Runtime> Action<'_, R> {
    fn snapshot(&self) -> Result<Snapshot, StepError> {
        Snapshot::take(self.app, self.effects).map_err(step)
    }

    /// FOR-FR-EWIO, FOR-FR-JWAH: the task of the change request at `at` on
    /// GitHub, and then its draft link.
    fn create_on_github(&mut self, at: usize, hld: &[String]) -> Result<(), StepError> {
        let draft_id = self.set[at].draft_id.clone();
        let fail = |e: FactoryError| StepError::new((e, Some(draft_id.clone())));
        if self.set[at].item_id.is_none() {
            let now = self.snapshot()?;
            let prompt = crate::drafts::read_draft_prompt(&now.root, &draft_id)
                .map_err(|_| fail(unknown_draft()))?;
            // GDP-FR-LQWE: a second attempt first looks for the issue that the
            // first one made.
            let resume = self.set[at].first_attempt_at.clone().map(|since| CreateResume {
                issue: self.set[at].issue.clone(),
                since,
                titles: self.set[at].attempt_titles.clone(),
            });
            let since = self.set[at].first_attempt_at.clone().unwrap_or_else(attempt_instant);
            let mut titles = self.set[at].attempt_titles.clone();
            if !titles.contains(&prompt.draft.name) {
                titles.push(prompt.draft.name.clone());
            }
            record(self.home, &draft_id, |u| {
                u.first_attempt_at = Some(since.clone());
                u.attempt_titles = titles.clone();
            })
            .map_err(fail)?;
            self.set[at].first_attempt_at = Some(since);
            self.set[at].attempt_titles = titles;
            let write = RowWrite::CreateTask(NewTaskRow {
                feature_id: self.feature_id.to_string(),
                title: prompt.draft.name.clone(),
                body: prompt.content.trim_end().to_string(),
                hld: hld.to_vec(),
                resume,
                taken: self.taken(at, &now),
            });
            let created = crate::delivery::github::delivery_target(self.app)
                .and_then(|target| apply_row(self.app, &target, &write));
            let number = match created {
                Ok(done) => done.number,
                Err(e) => return Err(fail(self.keep_partial(at, e))),
            };
            let item_id = issue_id(number);
            record(self.home, &draft_id, |u| u.item_id = Some(item_id.clone())).map_err(fail)?;
            self.set[at].item_id = Some(item_id);
            crate::synthesis_store::state::share_draft(self.app, &draft_id);
        }
        let item_id = self.set[at].item_id.clone().unwrap_or_default();
        let snapshot = self.snapshot()?;
        let wanted = ChangeRequestRef::Draft { draft_id: draft_id.clone() };
        let linked = snapshot
            .view
            .item(&item_id)
            .is_some_and(|i| i.change_request.as_ref() == Some(&wanted));
        if !linked {
            link_draft(self.app, &snapshot, &item_id, &draft_id).map_err(fail)?;
        }
        Ok(())
    }

    /// GDP-FR-LQWE: the issues that a lookup never takes: those of the other
    /// change requests of the set, and each one that has a change request.
    fn taken(&self, at: usize, now: &Snapshot) -> Vec<u64> {
        let issue = |id: &str| match parse_item_id(id) {
            Some(PlanRef::Issue(number)) => Some(number),
            _ => None,
        };
        let linked = now.view.items.iter().filter(|i| i.change_request.is_some());
        self.set
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .filter_map(|(_, u)| issue(u.item_id.as_deref()?))
            .chain(linked.filter_map(|i| issue(&i.item_id)))
            .chain(
                self.set
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != at)
                    .filter_map(|(_, u)| u.issue.as_ref().map(|i| i.number)),
            )
            .collect()
    }

    /// FOR-FR-JWAH, GDP-FR-WIJB: keep the issue that a failed create made.
    fn keep_partial(&mut self, at: usize, mut error: DeliveryError) -> FactoryError {
        let issue: Option<CreatedIssue> = error.take_partial().and_then(|p| p.issue);
        if let Some(issue) = issue {
            let draft_id = self.set[at].draft_id.clone();
            if let Err(e) = record(self.home, &draft_id, |u| u.issue = Some(issue.clone())) {
                return e;
            }
            self.set[at].issue = Some(issue);
        }
        FactoryError::from_delivery(error)
    }

    /// FOR-FR-YVYL: all tasks and all edges of a Flow plan in one validated
    /// write. A refusal writes nothing.
    fn create_in_flow(&mut self, flow_id: &str, hld: &[String]) -> Result<(), StepError> {
        let snapshot = self.snapshot()?;
        let mut plan = snapshot.plan.clone();
        let mut set = self.set.clone();
        for change in set.iter_mut().filter(|u| u.item_id.is_none()) {
            let prompt = crate::drafts::read_draft_prompt(&snapshot.root, &change.draft_id)
                .map_err(|_| StepError::new((unknown_draft(), Some(change.draft_id.clone()))))?;
            let id = crate::map_plan::flow_rows::new_item_id(&plan.document, Kind::Task);
            let description = crate::map_plan::flow_rows::first_paragraph(&prompt.content);
            plan.document.items.push(Item {
                id: id.clone(),
                kind: Kind::Task,
                name: prompt.draft.name.clone(),
                description: (!description.is_empty()).then_some(description),
                artifact_ids: None,
                parent_id: Some(self.feature_id.to_string()),
                draft_id: Some(change.draft_id.clone()),
                footprint: None,
                due: None,
                release: None,
                priority: None,
                hld: (!hld.is_empty()).then(|| hld.to_vec()),
            });
            change.item_id = Some(id);
        }
        let steps = missing_edges(&set, &plan);
        let after = apply_change(&plan.document, &steps).map_err(step)?;
        if after == snapshot.plan.document {
            return Ok(());
        }
        write_flow(self.app, flow_id, &after).map_err(step)?;
        let ids: Vec<(String, Option<String>)> =
            set.iter().map(|u| (u.draft_id.clone(), u.item_id.clone())).collect();
        update(self.home, |state| {
            for u in &mut state.unpublished {
                if let Some((_, item)) = ids.iter().find(|(d, _)| *d == u.draft_id) {
                    u.item_id = item.clone();
                }
            }
            Ok(())
        })
        .map_err(step)?;
        self.set = set;
        for (draft_id, _) in &ids {
            crate::synthesis_store::state::share_draft(self.app, draft_id);
        }
        Ok(())
    }

    /// FOR-FR-EWIO to FOR-FR-YVYL: the steps of the action, up to the first
    /// failure. Answers the first status that GitHub did not take.
    fn run(&mut self, approve: bool) -> Result<Option<FactoryError>, StepError> {
        let first = self.snapshot()?;
        let hld = first.plan.state(self.feature_id).map(|s| s.hld.clone()).unwrap_or_default();
        match &first.plan.source {
            PlanSource::File { flow_id } => {
                let flow_id = flow_id.clone();
                self.create_in_flow(&flow_id, &hld)?;
            }
            PlanSource::Github => {
                for at in 0..self.set.len() {
                    self.create_on_github(at, &hld)?;
                }
                let plan = self.snapshot()?.plan;
                let steps = missing_edges(&self.set, &plan);
                if !steps.is_empty() {
                    write_change(self.app, &plan, &steps).map_err(step)?;
                }
            }
            PlanSource::None => return Err(step(FactoryError::unknown_item())),
        }
        let mut status_error = None;
        if approve {
            // FOR-FR-FDHE: the feature first, then each task in its order.
            let of_task = self.set.iter().filter_map(|u| Some((u.item_id.clone()?, &u.draft_id)));
            let targets: Vec<(String, Option<String>)> =
                std::iter::once((self.feature_id.to_string(), None))
                    .chain(of_task.map(|(item, draft)| (item, Some(draft.clone()))))
                    .collect();
            for (item_id, draft_id) in targets {
                let approved = self
                    .snapshot()?
                    .view
                    .item(&item_id)
                    .is_some_and(|i| i.approval == ApprovalState::Approved);
                if approved {
                    continue;
                }
                let answer =
                    approve_at_and_mark(self.app, self.buffer, self.effects, &item_id, None)
                        .map_err(|e| StepError::new((e, draft_id)))?;
                status_error = status_error.or(answer.status_error);
            }
        }
        let done: HashSet<&str> = self.set.iter().map(|u| u.draft_id.as_str()).collect();
        update(self.home, |state| {
            state.unpublished.retain(|u| !done.contains(u.draft_id.as_str()));
            Ok(())
        })
        .map_err(step)?;
        Ok(status_error)
    }
}

/// `create_feature_tasks(feature_id, plan_revision, order, approve)`.
pub fn create_feature_tasks_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    args: CreateTasks<'_>,
) -> Result<FeatureTasksAnswer, FactoryError> {
    let op = Op::start(app, buffer, "create_feature_tasks");
    let run = || {
        let key = super::store::home(app)?.project_key;
        let lock = super::store::publish_lock_for(&key);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects)?;
        // FOR-FR-NVRM: each refusal comes before the first write.
        snapshot.plan.require_revision(args.plan_revision)?;
        let feature = snapshot.plan.item(args.feature_id).ok_or_else(FactoryError::unknown_item)?;
        if feature.kind != Kind::Feature {
            return Err(FactoryError::new(ERR_NOT_A_FEATURE, "The item is not a feature."));
        }
        if snapshot.view.item(args.feature_id).is_some_and(|i| i.delivered_outside) {
            return Err(FactoryError::new(
                ERR_DELIVERED_OUTSIDE,
                "GitHub reports this feature as done.",
            ));
        }
        let set: Vec<UnpublishedChangeRequest> = snapshot
            .unpublished()
            .into_iter()
            .filter(|u| u.feature_id == args.feature_id)
            .filter(|u| args.only.is_none_or(|only| only.contains(&u.draft_id)))
            .collect();
        if set.is_empty() {
            return Err(FactoryError::new(
                ERR_NOTHING_TO_CREATE,
                "The feature has no change request without a task.",
            ));
        }
        let set = ordered(set, args.order, &snapshot)?;
        // FOR-FR-NVRM: no edge can hold this order yet, and without it the work
        // would start too early.
        let own: HashSet<&str> = set.iter().map(|u| u.draft_id.as_str()).collect();
        let waits = |u: &&UnpublishedChangeRequest| {
            u.after.iter().any(|id| !own.contains(id.as_str()) && snapshot.plan.item(id).is_none())
        };
        if let Some(found) = set.iter().find(waits) {
            return Err(waits_for_left_out(&found.draft_id));
        }
        // FOR-FR-JWAH: the order that the author confirmed is the one that a
        // second call continues with.
        update(&snapshot.home, |state| {
            for u in &mut state.unpublished {
                if let Some(now) = set.iter().find(|s| s.draft_id == u.draft_id) {
                    u.after = now.after.clone();
                }
            }
            Ok(())
        })?;
        let mut action =
            Action { app, buffer, effects, feature_id: args.feature_id, home: &snapshot.home, set };
        let outcome = action.run(args.approve).map_err(|e| *e);
        let plan_items: Vec<FeatureTask> = action
            .set
            .iter()
            .map(|u| FeatureTask { draft_id: u.draft_id.clone(), item_id: u.item_id.clone() })
            .collect();
        let answer = match outcome {
            Ok(status_error) => {
                FeatureTasksAnswer { tasks: plan_items, complete: true, error: None, status_error }
            }
            // A failure before the first task is a refusal: nothing is written.
            Err((error, _))
                if snapshot.plan.source != PlanSource::Github
                    && plan_items.iter().all(|t| t.item_id.is_none()) =>
            {
                return Err(error);
            }
            Err((error, draft_id)) => {
                op.note(
                    "factory tasks of a feature are not complete",
                    crate::log_fields! {
                        "feature_id" => args.feature_id,
                        "code" => &error.code,
                        "created" => plan_items.iter().filter(|t| t.item_id.is_some()).count(),
                        "count" => plan_items.len(),
                    },
                );
                let error =
                    FeatureTasksError { code: error.code, message: error.message, draft_id };
                FeatureTasksAnswer {
                    tasks: plan_items,
                    complete: false,
                    error: Some(error),
                    status_error: None,
                }
            }
        };
        if let Ok(after) = Snapshot::take(app, effects) {
            emit_if_changed(app, &after, true);
        }
        super::recompute::schedule(app);
        Ok(answer)
    };
    let answer = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "feature_id" => args.feature_id,
        "count" => answer.tasks.len(),
        "complete" => answer.complete,
        "approve" => args.approve,
    });
    Ok(answer)
}
