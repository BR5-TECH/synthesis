//! FOR-FR-SREF, FOR-FR-UTFO: the plan as the orchestrator reads it, through
//! `DSR-delivery-source.md`. The orchestrator keeps no copy of it.

use tauri::{AppHandle, Runtime};

use crate::delivery::source::DeliverySource;
use crate::factory::settings::project_root;
use crate::factory::FactoryError;
use crate::flow_delivery::ItemDeliveryState;
use crate::flow_validation::model::FlowDocument;

/// Where the plan lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanSource {
    /// The project has no delivery source: the plan is empty.
    None,
    /// A Flow file of the project.
    File { flow_id: String },
    /// A GitHub Project (`GDP-github-delivery-plan.md`).
    Github,
}

/// The plan with the delivery state of each item, and its revision.
#[derive(Clone, Debug)]
pub struct Plan {
    pub source: PlanSource,
    pub document: FlowDocument,
    pub states: Vec<ItemDeliveryState>,
    /// FOR-FR-UTFO.
    pub revision: String,
    /// GDP: the tracker `updated_at` of each item of a GitHub plan.
    pub updated_at: Vec<(String, String)>,
}

/// FOR-FR-UTFO: the plan revision is the sha256 of the plan's Flow document as
/// the orchestrator read it.
pub fn revision_of(document: &FlowDocument) -> String {
    let text = serde_json::to_string(document).unwrap_or_default();
    crate::fs::sha256_bytes(text.as_bytes())
}

impl Plan {
    /// The empty plan of a project with no delivery source.
    pub fn empty() -> Self {
        let document = FlowDocument::default();
        Plan {
            source: PlanSource::None,
            revision: revision_of(&document),
            document,
            states: Vec::new(),
            updated_at: Vec::new(),
        }
    }

    /// A plan of a Flow file, from its parts. Used by the tests and by the
    /// queue preview.
    pub fn of(source: PlanSource, document: FlowDocument, states: Vec<ItemDeliveryState>) -> Self {
        Plan { source, revision: revision_of(&document), document, states, updated_at: Vec::new() }
    }

    pub fn item(&self, id: &str) -> Option<&crate::flow_validation::model::Item> {
        self.document.items.iter().find(|i| i.id == id)
    }

    pub fn state(&self, id: &str) -> Option<&ItemDeliveryState> {
        self.states.iter().find(|s| s.item_id == id)
    }

    /// FOR-FR-UTFO: refuse with `stale_plan` where `revision` is not the
    /// current one.
    pub fn require_revision(&self, revision: &str) -> Result<(), FactoryError> {
        if revision == self.revision {
            Ok(())
        } else {
            Err(FactoryError::stale_plan())
        }
    }
}

/// FOR-FR-SREF: read the plan of the delivery source. A GitHub plan is read
/// from its read cache where one exists (GDP-FR-QSHX with `refresh` false).
pub fn read_plan<R: Runtime>(app: &AppHandle<R>) -> Result<Plan, FactoryError> {
    let source =
        crate::delivery::source::resolve_source(app).map_err(FactoryError::from_delivery)?;
    match source {
        DeliverySource::None { .. } => Ok(Plan::empty()),
        DeliverySource::Github { .. } => {
            let plan = crate::delivery::github::load_plan_impl(app, false)
                .map_err(FactoryError::from_delivery)?;
            let updated_at =
                plan.tracker.iter().map(|t| (t.item_id.clone(), t.updated_at.clone())).collect();
            Ok(Plan {
                source: PlanSource::Github,
                revision: revision_of(&plan.document),
                document: plan.document,
                states: plan.states,
                updated_at,
            })
        }
        DeliverySource::File { flow_id, .. } => {
            let root = project_root(app)?;
            let document = crate::delivery::source::publish::read_valid_flow(&root, &flow_id)
                .map_err(FactoryError::from_delivery)?;
            let states = crate::flow_delivery::compute_delivery_state(
                app,
                &root,
                &document,
                &crate::flow_delivery::TrackerFacts::new(),
            )
            .items;
            Ok(Plan::of(PlanSource::File { flow_id }, document, states))
        }
    }
}
