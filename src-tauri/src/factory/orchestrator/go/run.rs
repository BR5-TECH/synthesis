//! FOR-FR-MPXG to FOR-FR-RJSG: `go_factory`. Each step can run again and makes
//! nothing twice, so the same call continues after a failure (FOR-FR-TNRU).
//! The level is the last step, because an approved item at the level
//! `next_gate` starts at once (FOR-FR-FVUV), and one that waits after a discard
//! starts by its accepted start (FOR-FR-RQEB).

use std::collections::{HashMap, HashSet};
use std::sync::TryLockError;

use tauri::{AppHandle, Runtime};

use crate::factory::error::{
    ERR_COST_GATE, ERR_GO_IN_PROGRESS, ERR_NOT_A_FEATURE, ERR_ORDER_CYCLE, ERR_PAUSED,
    ERR_SCOPE_CHANGED,
};
use crate::factory::settings::change_record;
use crate::factory::FactoryError;
use crate::logging::{log_info, Domain, LogBuffer};
use crate::map_plan::{MapPlanRow, RowFields, RowState};
use crate::project_settings::factory_settings::{
    AutonomyLevel, FactorySettingsRecord, FeatureMergeRule, ItemAutonomy, MergeRule,
};

use super::super::effects::FactoryEffects;
use super::super::events::emit_if_changed;
use super::super::model::{ApprovalState, HeldBy, Hold, ItemStatus, TaskOrder};
use super::super::oplog::Op;
use super::super::ops_create_tasks::{add_feature_tasks_impl, waits_for_left_out, CreateTasks};
use super::super::ready::approve_at_and_mark;
use super::super::snapshot::Snapshot;
use super::super::start::start_factory_runs_impl;
use super::super::store::UnpublishedTask;
use super::super::store::{go_lock_for, home, start_lock_for, update, FactoryHome};
use super::cover::{cover, text_fingerprint};
use super::model::{Creates, Go, GoAnswer, GoError, GoRecord, GoStep, Made, PackageKind, Seen};
use super::package::{self, from_map};
use super::preview::level_targets;

/// What stopped a step, with the id that it is about. Boxed, so the steps
/// return a small value.
type StepError = Box<(FactoryError, Option<String>)>;

fn plain(error: FactoryError) -> StepError {
    Box::new((error, None))
}

fn about(id: &str) -> impl Fn(FactoryError) -> StepError + '_ {
    move |error| Box::new((error, Some(id.to_string())))
}

fn scope_changed(id: &str) -> FactoryError {
    FactoryError {
        key: Some(id.to_string()),
        ..FactoryError::new(ERR_SCOPE_CHANGED, "The work changed since you read it.")
    }
}

/// One run of a Go.
struct Action<'a, R: Runtime> {
    app: &'a AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &'a dyn FactoryEffects<R>,
    home: FactoryHome,
    go: Go,
    /// The agent answers this Go, so the rows ask for no answer (MPR-FR-GOKE).
    answered: bool,
    record: GoRecord,
    status_error: Option<FactoryError>,
}

impl<R: Runtime> Action<'_, R> {
    fn snapshot(&self) -> Result<Snapshot, FactoryError> {
        Snapshot::take(self.app, self.effects)
    }

    /// FOR-FR-TNRU: keep where the Go is.
    fn store(&self) -> Result<(), FactoryError> {
        let record = self.record.clone();
        update(&self.home, |state| {
            state.gos.retain(|g| g.scope != record.scope);
            state.gos.push(record);
            Ok(())
        })
    }

    fn saw(&self, id: &str) -> Option<&Seen> {
        self.go.seen.iter().find(|s| s.id == id)
    }

    fn made(&self, row_key: &str) -> Option<&Made> {
        self.record.made.iter().find(|m| m.row_key == row_key)
    }

    /// MPR-FR-GOKE: accept the rows of the package that the author saw.
    fn accept_package(&mut self) -> Result<(), StepError> {
        let scope = self.go.scope.clone();
        let Some((discussion, proposal_id, row_key, edits)) = package::parts(&scope) else {
            return Ok(());
        };
        let snapshot = self.snapshot().map_err(plain)?;
        let settings = crate::delivery::source::load_settings(&snapshot.root)
            .map_err(|e| plain(FactoryError::from_delivery(e)))?;
        let read = || {
            let proposal = package::proposal_of(self.app, discussion, proposal_id)?;
            package::package_of(proposal, row_key, edits, &settings)
        };
        let rows = read().map_err(plain)?.rows;
        for key in rows {
            let package = read().map_err(plain)?;
            let row =
                package.row(&key).cloned().ok_or_else(|| plain(FactoryError::unknown_item()))?;
            let milestone = matches!(row.fields, RowFields::CreateMilestone(_));
            // FOR-FR-DITV: the task of a defect has no line of its own.
            let of_defect = package.makes == PackageKind::Defect;
            if !milestone && !of_defect && self.saw(&key).is_none() {
                continue;
            }
            let own = edits.iter().find(|e| e.row_key == key).map(|e| &e.edits);
            let accept = |retry: bool| {
                let target = (discussion, proposal_id, key.as_str());
                crate::map_plan::accept_row_in_go(self.app, target, own, retry, self.answered)
            };
            let after = match row.state {
                RowState::Accepted => package.proposal,
                RowState::Waiting => accept(false).map_err(|e| about(&key)(from_map(e)))?,
                // MPR-FR-SKZQ: another failure needs new rows of the agent. The
                // error of the row says why.
                RowState::Failed if !crate::map_plan::retryable_failure(&row) => package.proposal,
                RowState::Failed => accept(true).map_err(|e| about(&key)(from_map(e)))?,
                RowState::Rejected => continue,
            };
            let done = after.rows.iter().find(|r| r.key == key).cloned().unwrap_or(row);
            if done.state != RowState::Accepted {
                let error = done.error.as_ref().map(|e| FactoryError::new(&e.code, &e.message));
                return Err(about(&key)(error.unwrap_or_else(FactoryError::unknown_item)));
            }
            if !milestone && self.made(&key).is_none() {
                // First, so that a Go that stops here does it again.
                if of_defect && key != row_key {
                    self.keep_linked(row_key).map_err(about(&key))?;
                }
                self.keep_made(&after, &done).map_err(about(&key))?;
            }
        }
        Ok(())
    }

    /// FOR-FR-TNRU: keep what a row made, as it is at its accept.
    fn keep_made(
        &mut self,
        proposal: &crate::map_plan::MapPlanProposal,
        row: &MapPlanRow,
    ) -> Result<(), FactoryError> {
        let snapshot = self.snapshot()?;
        let found = match &row.fields {
            RowFields::NewTask(_) => package::made_task(row).and_then(|id| {
                let (_, fingerprint) = text_fingerprint(&snapshot, &id)?;
                Some((id, fingerprint))
            }),
            _ => crate::map_plan::made_item(proposal, &row.key).and_then(|id| {
                let fingerprint = snapshot.fingerprints.get(&id)?.clone();
                Some((id, fingerprint))
            }),
        };
        let (id, fingerprint) = found.ok_or_else(FactoryError::unknown_item)?;
        self.record.made.push(Made { row_key: row.key.clone(), id, fingerprint });
        self.store()
    }

    /// FOR-FR-GNME: the defect of a package has its task now, which is
    /// a part of its fingerprint. The author saw both.
    fn keep_linked(&mut self, row_key: &str) -> Result<(), FactoryError> {
        let snapshot = self.snapshot()?;
        let Some(made) = self.record.made.iter_mut().find(|m| m.row_key == row_key) else {
            return Err(FactoryError::unknown_item());
        };
        // MPR-FR-FKSW: a task that was not linked leaves the defect with none.
        let linked = snapshot.view.item(&made.id).is_some_and(|i| i.task_text.is_some());
        if !linked {
            return Err(FactoryError::new(
                crate::factory::error::ERR_NO_TASK_TEXT,
                "The task was not linked to the defect.",
            ));
        }
        made.fingerprint = snapshot.fingerprints.get(&made.id).cloned().unwrap_or_default();
        self.store()
    }

    /// The feature or the defect of a package scope, once it exists.
    fn made_head(&self) -> Option<String> {
        let (_, _, row_key, _) = package::parts(&self.go.scope)?;
        self.made(row_key).map(|m| m.id.clone())
    }

    /// The plan item, or the task that is not in the plan yet, that `id` of the author's
    /// surface names, with the fingerprint that the author saw.
    fn resolve(&self, id: &str) -> (String, String) {
        match self.made(id) {
            Some(made) => (made.id.clone(), made.fingerprint.clone()),
            None => {
                let fingerprint = self.saw(id).map(|s| s.fingerprint.clone());
                (id.to_string(), fingerprint.unwrap_or_default())
            }
        }
    }

    /// The rows of the proposal of a package scope, as they are now.
    fn rows_of_proposal(&self) -> Result<Vec<MapPlanRow>, StepError> {
        match package::parts(&self.go.scope) {
            None => Ok(Vec::new()),
            Some((discussion, proposal, _, _)) => {
                let found = package::proposal_of(self.app, discussion, proposal).map_err(plain)?;
                Ok(found.rows)
            }
        }
    }

    /// FOR-FR-NVRM: the plan items of the tasks that the author saw.
    fn create_tasks(&mut self) -> Result<(), StepError> {
        let covered: HashSet<String> = self.go.seen.iter().map(|s| self.resolve(&s.id).0).collect();
        let rows = self.rows_of_proposal()?;
        // FOR-FR-VGKX: a row that an earlier Go accepted stands for its task.
        let task_or_new = |id: &String| {
            let earlier = || rows.iter().find(|r| r.key == *id).and_then(package::made_task);
            self.made(id).map(|m| m.id.clone()).or_else(earlier).unwrap_or_else(|| id.clone())
        };
        let order: Vec<TaskOrder> = self
            .go
            .order
            .iter()
            .map(|o| TaskOrder {
                task_id: task_or_new(&o.task_id),
                after: o.after.iter().map(task_or_new).collect(),
            })
            .collect();
        loop {
            let snapshot = self.snapshot().map_err(plain)?;
            let left: Vec<_> = snapshot
                .unpublished()
                .into_iter()
                .filter(|u| covered.contains(&u.task_id))
                .collect();
            if left.is_empty() {
                return Ok(());
            }
            let free = free_of_others(&left, &order);
            let Some(first) = free.first() else { return Err(plain(order_cycle())) };
            let of_feature: HashSet<String> = free
                .iter()
                .filter(|u| u.feature_id == first.feature_id)
                .map(|u| u.task_id.clone())
                .collect();
            let order: Vec<TaskOrder> =
                order.iter().filter(|o| of_feature.contains(&o.task_id)).cloned().collect();
            let answer = add_feature_tasks_impl(
                self.app,
                self.buffer,
                self.effects,
                CreateTasks {
                    feature_id: &first.feature_id,
                    plan_revision: &snapshot.plan.revision,
                    order: &order,
                    only: Some(&of_feature),
                    approve: false,
                },
            )
            .map_err(|error| {
                let id = error.key.as_deref().map(|d| self.surface_id(d));
                Box::new((error, id))
            })?;
            if let Some(error) = answer.error {
                let id = error.task_id.map(|d| self.surface_id(&d));
                return Err(Box::new((FactoryError::new(&error.code, error.message), id)));
            }
        }
    }

    /// The id by which the author's surface knows a task.
    fn surface_id(&self, task_id: &str) -> String {
        let made = self.record.made.iter().find(|m| m.id == task_id);
        made.map_or_else(|| task_id.to_string(), |m| m.row_key.clone())
    }

    /// The plan item of an id of the author's surface, once it exists.
    fn item_of(&self, snapshot: &Snapshot, id: &str) -> Option<String> {
        let (id, _) = self.resolve(id);
        if snapshot.view.item(&id).is_some() {
            return Some(id);
        }
        snapshot.plan_item_of(&id)
    }

    /// FOR-FR-RGWB: the holds of the author, before the approval of the items.
    fn hold(&mut self) -> Result<(), StepError> {
        let snapshot = self.snapshot().map_err(plain)?;
        let mut holds: Vec<Hold> = Vec::new();
        for hold in &self.go.hold {
            let Some(item_id) = self.item_of(&snapshot, &hold.item_id) else { continue };
            // An item that runs, or that is finished, is held no more.
            let status = snapshot.view.status(&item_id);
            let open = matches!(
                status,
                Some(
                    ItemStatus::NotApproved
                        | ItemStatus::Ready
                        | ItemStatus::Waiting
                        | ItemStatus::Held
                )
            );
            let until: Vec<String> =
                hold.until.iter().filter_map(|id| self.item_of(&snapshot, id)).collect();
            if open && !until.is_empty() {
                holds.push(Hold { item_id, until, by: HeldBy::Author });
            }
        }
        update(&self.home, |state| {
            for hold in holds {
                state.holds.retain(|h| h.item_id != hold.item_id);
                state.holds.push(hold);
            }
            Ok(())
        })
        .map_err(plain)
    }

    /// FOR-FR-RJSG: the merge rule of the feature of the scope.
    fn set_merge_rule(&mut self) -> Result<(), StepError> {
        let Some(rule) = self.go.merge_rule else { return Ok(()) };
        let feature = match &self.go.scope {
            super::model::GoScope::Feature { item_id } => Some(item_id.clone()),
            _ => self.made_head(),
        };
        let Some(feature) = feature else { return Ok(()) };
        let snapshot = self.snapshot().map_err(plain)?;
        change_record(&snapshot.root, |record| {
            put_feature_rule(record, &feature, Some(rule));
            Ok(())
        })
        .map_err(plain)
    }

    /// FOR-FR-IKPU: approve each item that the author saw, the features first.
    /// FOR-FR-LPUN: an item that changed since then stops the Go.
    fn approve(&mut self) -> Result<(), StepError> {
        let seen = self.go.seen.clone();
        for entry in &seen {
            let snapshot = self.snapshot().map_err(about(&entry.id))?;
            let item_id = self
                .item_of(&snapshot, &entry.id)
                .ok_or_else(|| about(&entry.id)(FactoryError::unknown_item()))?;
            let done = snapshot
                .view
                .item(&item_id)
                .is_some_and(|i| i.approval == ApprovalState::Approved || i.status.is_finished());
            if done {
                continue;
            }
            let (known, fingerprint) = self.resolve(&entry.id);
            // A task has the fingerprint of the task that the author saw.
            let now = if known == item_id {
                snapshot.fingerprints.get(&item_id).cloned()
            } else {
                text_fingerprint(&snapshot, &known).map(|(_, f)| f)
            };
            if now.as_deref() != Some(fingerprint.as_str()) {
                return Err(about(&entry.id)(scope_changed(&entry.id)));
            }
            let answer = approve_at_and_mark(self.app, self.buffer, self.effects, &item_id, None)
                .map_err(about(&entry.id))?;
            if self.status_error.is_none() {
                self.status_error = answer.status_error;
            }
        }
        Ok(())
    }

    /// FOR-FR-FVUV: the level of the scope, last.
    fn set_level(&mut self) -> Result<(), StepError> {
        let snapshot = self.snapshot().map_err(plain)?;
        let targets = level_targets(&snapshot, &self.go.scope, self.made_head().as_deref());
        change_record(&snapshot.root, |record| {
            record.item_autonomy.retain(|m| !targets.contains(&m.item_id));
            let next = |id: String| ItemAutonomy { item_id: id, level: AutonomyLevel::NextGate };
            record.item_autonomy.extend(targets.into_iter().map(next));
            Ok(())
        })
        .map_err(plain)?;
        self.accept_discarded().map_err(plain)?;
        self.start_adhoc(&snapshot)
    }

    /// FOR-FR-RQEB: no level starts an item that waits after a discard, so the
    /// Go accepts its start. The start lock keeps the item from a start between
    /// the read and the write.
    fn accept_discarded(&self) -> Result<(), FactoryError> {
        let lock = start_lock_for(&self.home.project_key);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = self.snapshot()?;
        let again: Vec<String> =
            self.go
                .seen
                .iter()
                .filter_map(|s| self.item_of(&snapshot, &s.id))
                .filter(|id| {
                    snapshot.view.item(id).is_some_and(|i| {
                        i.waits_after_discard && i.level == AutonomyLevel::NextGate
                    })
                })
                .collect();
        if again.is_empty() {
            return Ok(());
        }
        update(&self.home, |state| {
            again.iter().for_each(|id| state.accept_start(id));
            Ok(())
        })?;
        log_info(
            self.app,
            self.buffer,
            &[Domain::Backend],
            "factory go accepted starts after a discard",
            crate::log_fields! { "items" => again.join(",") },
        );
        Ok(())
    }

    /// No level holds for an ad-hoc item, so the Go starts it. A pause and a
    /// limit leave the item `ready`, as for each other start (FOR-FR-RJSG).
    fn start_adhoc(&self, snapshot: &Snapshot) -> Result<(), StepError> {
        let ready: Vec<String> = self
            .go
            .seen
            .iter()
            .filter(|s| snapshot.store.adhoc_item(&s.id).is_some())
            .filter(|s| snapshot.view.status(&s.id) == Some(ItemStatus::Ready))
            .map(|s| s.id.clone())
            .collect();
        if ready.is_empty() {
            return Ok(());
        }
        let started =
            start_factory_runs_impl(self.app, self.buffer, self.effects, ready, Vec::new())
                .map_err(plain)?;
        match started.refused.iter().find(|r| r.reason != ERR_PAUSED && r.reason != ERR_COST_GATE) {
            None => Ok(()),
            Some(refused) => Err(about(&refused.item_id)(FactoryError::new(
                &refused.reason,
                "The run did not start.",
            ))),
        }
    }

    fn run(&mut self) -> Result<(), StepError> {
        for step in [
            GoStep::Package,
            GoStep::Tasks,
            GoStep::Holds,
            GoStep::MergeRule,
            GoStep::Approvals,
            GoStep::Level,
        ] {
            self.record.step = step;
            match step {
                GoStep::Package => self.accept_package()?,
                GoStep::Tasks => self.create_tasks()?,
                GoStep::Holds => self.hold()?,
                GoStep::MergeRule => self.set_merge_rule()?,
                GoStep::Approvals => self.approve()?,
                GoStep::Level => self.set_level()?,
            }
        }
        Ok(())
    }
}

/// FOR-FR-TNRU: what the rows of a package made, for a new look of the author at
/// it. The new fingerprint is the one that the author sees now.
fn made_as_seen(made: &[Made], seen: &[Seen]) -> Vec<Made> {
    let mut made = made.to_vec();
    for entry in &mut made {
        if let Some(now) = seen.iter().find(|s| s.id == entry.row_key) {
            entry.fingerprint = now.fingerprint.clone();
        }
    }
    made
}

/// FMR-FR-FJRP: the own merge rule of a feature, or none.
pub fn put_feature_rule(
    record: &mut FactorySettingsRecord,
    feature_id: &str,
    rule: Option<MergeRule>,
) {
    record.feature_merge_rules.retain(|r| r.item_id != feature_id);
    if let Some(rule) = rule {
        record.feature_merge_rules.push(FeatureMergeRule { item_id: feature_id.to_string(), rule });
    }
}

fn order_cycle() -> FactoryError {
    FactoryError::new(ERR_ORDER_CYCLE, "The tasks wait for each other.")
}

/// FOR-FR-RQTB: the tasks of `left` that wait for no one of another
/// feature in it, also not through one of their own feature.
fn free_of_others<'a>(
    left: &'a [UnpublishedTask],
    order: &'a [TaskOrder],
) -> Vec<&'a UnpublishedTask> {
    let after = |u: &'a UnpublishedTask| {
        order.iter().find(|o| o.task_id == u.task_id).map_or(&u.after, |o| &o.after)
    };
    let mut free: Vec<&UnpublishedTask> = left.iter().collect();
    loop {
        let waits = |u: &&'a UnpublishedTask| {
            after(u).iter().filter(|id| **id != u.task_id).any(|id| {
                let other = left.iter().find(|o| o.task_id == *id);
                other.is_some_and(|o| {
                    o.feature_id != u.feature_id || !free.iter().any(|f| f.task_id == *id)
                })
            })
        };
        let next: Vec<_> = free.iter().copied().filter(|u| !waits(u)).collect();
        if next.len() == free.len() {
            return next;
        }
        free = next;
    }
}

/// Whether the new work of a Go waits for itself, also between two features.
fn has_cycle(creates: &[Creates]) -> bool {
    let mut open: Vec<&Creates> = creates.iter().collect();
    loop {
        let waits = |c: &&Creates| c.after.iter().any(|a| open.iter().any(|o| o.id == *a));
        let left: Vec<&Creates> = open.iter().copied().filter(waits).collect();
        if left.len() == open.len() {
            return !left.is_empty();
        }
        open = left;
    }
}

/// FOR-FR-LPUN: refuse where something that the author saw is not the same now,
/// or where a task waits for one that the author left out.
fn check_seen<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    go: &Go,
) -> Result<(), FactoryError> {
    let now = cover(app, snapshot, &go.scope, &go.order)?;
    let current: HashMap<&str, &str> =
        now.seen.iter().map(|s| (s.id.as_str(), s.fingerprint.as_str())).collect();
    let changed =
        go.seen.iter().find(|s| current.get(s.id.as_str()) != Some(&s.fingerprint.as_str()));
    if let Some(changed) = changed {
        return Err(scope_changed(&changed.id));
    }
    let seen: HashSet<&str> = go.seen.iter().map(|s| s.id.as_str()).collect();
    let created: HashSet<&str> = now.creates.iter().map(|c| c.id.as_str()).collect();
    let orphan = now.creates.iter().find(|c| {
        seen.contains(c.id.as_str())
            && (now.waits_outside.contains(&c.id)
                || c.after
                    .iter()
                    .any(|a| created.contains(a.as_str()) && !seen.contains(a.as_str())))
    });
    if has_cycle(&now.creates) {
        return Err(order_cycle());
    }
    // The feature of each item that the author saw is one of them, because
    // nothing of a feature that is not approved starts.
    let headless = now.creates.iter().find(|c| {
        seen.contains(c.id.as_str())
            && now.approves.contains(&c.feature_id)
            && !seen.contains(c.feature_id.as_str())
    });
    orphan.or(headless).map_or(Ok(()), |found| Err(waits_for_left_out(&found.id)))
}

/// FOR-FR-RJSG: whether the scope is one feature, which can have a merge rule.
fn takes_merge_rule<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &Snapshot,
    scope: &super::model::GoScope,
) -> Result<bool, FactoryError> {
    Ok(matches!(scope, super::model::GoScope::Feature { .. })
        || package::made_by(app, snapshot, scope)? == Some(PackageKind::Feature))
}

/// FOR-FR-MPXG: `go_factory(scope, plan_revision, seen, order, hold,
/// merge_rule)`. `answered` says that the agent answers this decision.
pub fn go_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    go: Go,
    answered: bool,
) -> Result<GoAnswer, FactoryError> {
    let op = Op::start(app, buffer, "go_factory");
    let (scope, count) = (go.scope.name(), go.seen.len());
    let run = || {
        let home = home(app)?;
        let lock = go_lock_for(&home.project_key);
        let _held = match lock.try_lock() {
            Ok(held) => held,
            // A Go that panicked holds nothing any more.
            Err(TryLockError::Poisoned(held)) => held.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(FactoryError::new(ERR_GO_IN_PROGRESS, "Another Go runs. Wait for it."))
            }
        };
        let snapshot = Snapshot::take(app, effects)?;
        let stored = go.scope.stored();
        let before = snapshot.store.gos.iter().find(|g| g.scope == stored);
        let record = match before.filter(|g| g.seen == go.seen) {
            // FOR-FR-TNRU: the same Go again. Its first steps changed the plan.
            Some(same) => same.clone(),
            None => {
                snapshot.plan.require_revision(&go.plan_revision)?;
                if go.merge_rule.is_some() && !takes_merge_rule(app, &snapshot, &go.scope)? {
                    return Err(FactoryError::new(
                        ERR_NOT_A_FEATURE,
                        "Only a feature has a merge rule of its own.",
                    ));
                }
                check_seen(app, &snapshot, &go)?;
                GoRecord {
                    scope: stored,
                    seen: go.seen.clone(),
                    made: before.map(|g| made_as_seen(&g.made, &go.seen)).unwrap_or_default(),
                    step: GoStep::Package,
                    error: None,
                }
            }
        };
        let mut action =
            Action { app, buffer, effects, home, go, answered, record, status_error: None };
        action.store()?;
        let error = action.run().err().map(|e| *e);
        action.record.error = error.as_ref().map(|(e, _)| e.code.clone());
        match &error {
            Some(_) => action.store()?,
            None => update(&action.home, |state| {
                state.gos.retain(|g| g.scope != action.record.scope);
                Ok(())
            })?,
        }
        let after = Snapshot::take(app, effects)?;
        emit_if_changed(app, &after, true);
        super::super::recompute::schedule(app);
        Ok(GoAnswer {
            complete: error.is_none(),
            step: error.is_some().then_some(action.record.step),
            error: error.map(|(e, id)| GoError { code: e.code, message: e.message, id }),
            status_error: action.status_error,
            state: after.state(after.roles(app)),
        })
    };
    let answer = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "scope" => scope,
        "seen" => count,
        "complete" => answer.complete,
        "step" => answer.step.map(GoStep::as_str).unwrap_or("done"),
        "code" => answer.error.as_ref().map(|e| e.code.as_str()).unwrap_or(""),
    });
    Ok(answer)
}
