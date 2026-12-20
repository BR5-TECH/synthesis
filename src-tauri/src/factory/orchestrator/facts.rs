//! HLI-FR-YBBI, HLI-FR-KMWT: the facts of the Factory state that the HLD
//! trace and the gap analysis read, in place of the plan alone.

use std::collections::HashMap;

use crate::factory::hld::{ChangeRequestRef, FactoryFacts, ItemRun};
use crate::flow_delivery::ItemDeliveryState;

use super::snapshot::Snapshot;
use super::status::{change_request_of, RunFact};
use super::store::StateFile;

/// The facts of one snapshot.
pub struct OrchestratorFacts<'a> {
    snapshot: &'a Snapshot,
}

impl<'a> OrchestratorFacts<'a> {
    pub fn of(snapshot: &'a Snapshot) -> Self {
        OrchestratorFacts { snapshot }
    }

    fn store(&self) -> &StateFile {
        &self.snapshot.store
    }

    fn runs_map(&self) -> &HashMap<String, RunFact> {
        &self.snapshot.runs
    }
}

impl FactoryFacts for OrchestratorFacts<'_> {
    /// FOR-FR-BUXI.
    fn status(&self, item_id: &str) -> Option<String> {
        self.snapshot.view.status(item_id).map(|s| s.as_str().to_string())
    }

    /// FOR-FR-VZGN.
    fn change_request(&self, state: &ItemDeliveryState) -> Option<ChangeRequestRef> {
        let item = self.snapshot.plan.item(&state.item_id)?;
        change_request_of(item, Some(state), self.store())
    }

    /// FOR-FR-BIPY: the runs of the task record in start order, with their
    /// states. A run that the run store no longer holds is left out.
    fn runs(&self, state: &ItemDeliveryState) -> Vec<ItemRun> {
        let Some(record) = self.store().task(&state.item_id) else { return Vec::new() };
        record
            .runs
            .iter()
            .filter_map(|id| {
                self.runs_map().get(id).map(|r| ItemRun { run_id: id.clone(), state: r.state })
            })
            .collect()
    }

    /// FOR-FR-OANR.
    fn merge_commit(&self, item_id: &str) -> Option<String> {
        self.store().task(item_id)?.merge_commit.clone().filter(|c| !c.is_empty())
    }

    /// FOR-FR-NYEM, FOR-FR-ZNDW.
    fn recorded_hash(&self, item_id: &str, feature_id: &str) -> Option<String> {
        self.store().recorded_hash(item_id, feature_id)
    }
}
