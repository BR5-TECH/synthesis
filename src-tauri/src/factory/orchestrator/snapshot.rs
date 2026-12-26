//! The inputs of the status function, read once per operation: the plan, the
//! Factory state, the settings, the run states, the fingerprints, and the
//! spend. Then the pure function of `status` gives the statuses.

use std::collections::{HashMap, HashSet};

use tauri::{AppHandle, Runtime};

use crate::factory::settings::{project_root, read_record};
use crate::factory::spend::ledger::{read_ledger, Ledger};
use crate::factory::spend::model::{gated_items, SpendScope};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::fs::RootFs;
use crate::project_settings::factory_settings::FactorySettingsRecord;

use super::effects::FactoryEffects;
use super::fingerprint::fingerprints;
use super::model::{AutonomyView, FactoryState, MergeRuleView, ResolvedRoles, UnpublishedView};
use super::plan::{read_plan, Plan};
use super::roles::{resolve_stored, roster};
use super::status::{compute, RunFact, StatusInputs, StatusView};
use super::store::{home, load, FactoryHome, StateFile};

/// Everything one operation reads, and the statuses it gives.
pub struct Snapshot {
    pub root: RootFs,
    pub home: FactoryHome,
    pub plan: Plan,
    pub store: StateFile,
    pub settings: FactorySettingsRecord,
    pub runs: HashMap<String, RunFact>,
    pub fingerprints: HashMap<String, String>,
    /// SPL-FR-HYLY: each scope with a limit that is reached.
    pub reached: Vec<SpendScope>,
    pub gated: HashSet<String>,
    pub view: StatusView,
}

/// FOR-FR-BIPY, FOR-FR-VCOV: a run that belongs to a task record and that
/// the record does not list yet: a run that `restart_graduation_run` made from
/// a run of the record (GRD-FR-ZAMI), or a run on the task branch whose start
/// the record did not get to write. A merge run is not a run of the item.
fn belongs(record: &super::store::TaskRecord, id: &str, fact: &RunFact) -> bool {
    if fact.is_merge || record.runs.iter().any(|r| r == id) {
        return false;
    }
    let restarted = fact.restarted_from.as_ref().is_some_and(|from| record.runs.contains(from));
    let on_branch =
        record.stream_id.as_deref().is_some_and(|s| !s.is_empty() && s == fact.stream_id);
    restarted || on_branch
}

/// FOR-FR-BIPY, FOR-FR-VCOV: add each run that belongs to a task record to
/// it, in the order of the run instants. Answers whether a record changed.
pub fn adopt_runs(store: &mut StateFile, runs: &HashMap<String, RunFact>) -> bool {
    let mut changed = false;
    for record in &mut store.tasks {
        loop {
            let mut found: Vec<(&String, &RunFact)> =
                runs.iter().filter(|(id, fact)| belongs(record, id, fact)).collect();
            found.sort_by(|a, b| a.1.updated_at.cmp(&b.1.updated_at).then(a.0.cmp(b.0)));
            let Some((id, _)) = found.first() else { break };
            record.runs.push((*id).clone());
            changed = true;
        }
    }
    changed
}

/// FOR-FR-OBVS: the drafts of the unpublished change requests that exist and are
/// `active`.
fn active_drafts(root: &RootFs, store: &StateFile) -> HashSet<String> {
    let drafts = store.unpublished.iter().map(|change| &change.draft_id);
    drafts.filter(|id| is_active(root, id)).cloned().collect()
}

fn is_active(root: &RootFs, draft_id: &str) -> bool {
    crate::drafts::draft_record(root, draft_id)
        .is_ok_and(|draft| draft.status == crate::drafts::DraftStatus::Active)
}

/// The statuses of `plan` with `store`, the other inputs as read.
pub fn view_of(
    root: &RootFs,
    plan: &Plan,
    store: &StateFile,
    settings: &FactorySettingsRecord,
    runs: &HashMap<String, RunFact>,
    fingerprints: &HashMap<String, String>,
    gated: &HashSet<String>,
) -> StatusView {
    let active_drafts = active_drafts(root, store);
    compute(&StatusInputs {
        document: &plan.document,
        states: &plan.states,
        store,
        active_drafts: &active_drafts,
        runs,
        fingerprints,
        project_level: settings.autonomy,
        item_levels: &settings.item_autonomy,
        paused: store.pause.is_some(),
        gated,
        done_on_tracker: &plan.done_on_tracker,
        outside_waits: &plan.outside_waits,
        shelf: &settings.shelf,
        project_merge_rule: settings.merge_rule,
        merge_rules: &settings.feature_merge_rules,
    })
}

impl Snapshot {
    /// Read the inputs and compute the statuses.
    pub fn take<R: Runtime>(
        app: &AppHandle<R>,
        effects: &dyn FactoryEffects<R>,
    ) -> Result<Snapshot, FactoryError> {
        let root = project_root(app)?;
        let home = home(app)?;
        let settings = read_record(&root)?;
        let plan = read_plan(app)?;
        let mut store = load(&home)?;
        let runs = effects.runs(app);
        adopt_runs(&mut store, &runs);
        let ledger = read_ledger(app, &home);
        Ok(Self::of_parts(root, home, plan, store, settings, runs, &ledger))
    }

    /// The snapshot of the inputs given.
    pub fn of_parts(
        root: RootFs,
        home: FactoryHome,
        plan: Plan,
        store: StateFile,
        settings: FactorySettingsRecord,
        runs: HashMap<String, RunFact>,
        ledger: &Ledger,
    ) -> Snapshot {
        let fingerprints = fingerprints(&root, &plan, &store);
        // SPL-FR-HYLY: a ledger that cannot be read gates each scope with a
        // limit.
        let reached = ledger.reached_scopes(&settings.limits);
        let gated = gated_items(&plan.document, &reached);
        let view = view_of(&root, &plan, &store, &settings, &runs, &fingerprints, &gated);
        Snapshot { root, home, plan, store, settings, runs, fingerprints, reached, gated, view }
    }

    /// Compute the statuses again after a change of the Factory state.
    pub fn with_store(mut self, store: StateFile) -> Snapshot {
        self.store = store;
        self.fingerprints = fingerprints(&self.root, &self.plan, &self.store);
        self.view = view_of(
            &self.root,
            &self.plan,
            &self.store,
            &self.settings,
            &self.runs,
            &self.fingerprints,
            &self.gated,
        );
        self
    }

    /// FOR contract surface `FactoryState`.
    pub fn state(&self, roles: ResolvedRoles) -> FactoryState {
        FactoryState {
            plan_revision: self.plan.revision.clone(),
            autonomy: AutonomyView {
                project: self.settings.autonomy,
                items: self.settings.item_autonomy.clone(),
            },
            merge_rule: MergeRuleView {
                project: self.settings.merge_rule,
                features: self.settings.feature_merge_rules.clone(),
            },
            shelf: self.settings.shelf.clone(),
            gos: self.store.gos.iter().map(super::go::model::GoView::of).collect(),
            paused: self.store.pause.clone(),
            items: self.view.items.clone(),
            order: self.view.order.clone(),
            queue_proposals: self.store.queue_proposals.clone(),
            // FOR-FR-VGKX: a surface reads each order as it holds now.
            unpublished: self
                .unpublished()
                .iter()
                .map(|u| UnpublishedView { after: self.order_of(u), ..UnpublishedView::of(u) })
                .collect(),
            roles,
        }
    }

    /// FOR-FR-OBVS: the unpublished change requests whose draft exists and is
    /// `active`. A record with no progress whose draft a plan item links is
    /// left out.
    pub fn unpublished(&self) -> Vec<super::store::UnpublishedChangeRequest> {
        self.store
            .unpublished
            .iter()
            .filter(|u| {
                let linked = self.view.items.iter().any(|i| {
                    matches!(&i.change_request,
                        Some(crate::factory::hld::ChangeRequestRef::Draft { draft_id }) if *draft_id == u.draft_id)
                });
                is_active(&self.root, &u.draft_id) && (!linked || u.item_id.is_some())
            })
            .cloned()
            .collect()
    }

    /// FOR-FR-VGKX: the task or the defect whose change request is the draft.
    /// The record of an unfinished creation can name a task that has no draft
    /// link yet.
    pub fn task_of(&self, draft_id: &str) -> Option<String> {
        let linked = self.view.items.iter().find(|i| {
            matches!(&i.change_request,
                Some(crate::factory::hld::ChangeRequestRef::Draft { draft_id: d }) if d == draft_id)
        });
        let made =
            || self.store.unpublished.iter().find(|u| u.draft_id == draft_id)?.item_id.clone();
        // An ad-hoc item is no part of the plan, so no edge can name it.
        let in_plan = |id: &String| self.plan.item(id).is_some();
        linked.map(|i| i.item_id.clone()).filter(in_plan).or_else(|| made().filter(in_plan))
    }

    /// FOR-FR-HJIP, FOR-FR-VGKX: the order with each draft that has a task
    /// replaced by the task. An id that names no change request and no task or
    /// defect goes. `own` holds the drafts that keep their id.
    pub fn resolved(&self, after: &[String], own: &HashSet<String>) -> Vec<String> {
        let open: HashSet<String> = self.unpublished().into_iter().map(|u| u.draft_id).collect();
        let is_work = |id: &str| {
            self.plan.item(id).is_some_and(|i| matches!(i.kind, Kind::Task | Kind::Defect))
        };
        let of = |id: &String| match own.contains(id) || is_work(id) {
            true => Some(id.clone()),
            false => self.task_of(id).or_else(|| open.contains(id).then(|| id.clone())),
        };
        after.iter().filter_map(of).collect()
    }

    /// FOR-FR-HJIP: the ids that an unpublished change request waits for. An id
    /// that names no change request and no plan item has no effect, for example
    /// the one of a dropped change request.
    pub fn order_of(&self, change: &super::store::UnpublishedChangeRequest) -> Vec<String> {
        let of_feature =
            self.unpublished().into_iter().filter(|u| u.feature_id == change.feature_id);
        self.resolved(&change.after, &of_feature.map(|u| u.draft_id).collect())
    }

    /// FOR-FR-NZVU: the role slots of the settings, resolved.
    pub fn roles<R: Runtime>(&self, app: &AppHandle<R>) -> ResolvedRoles {
        resolve_stored(app, &self.settings.roles, &roster(app, &self.root, &self.home.project_key))
    }
}
