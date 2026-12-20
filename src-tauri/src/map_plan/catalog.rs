//! MPR-FR-CTLG, MPR-FR-MYVF: the plan catalog of `"read map plan catalog"`,
//! for a GitHub source or a `file` source. It writes nothing.

use serde::Serialize;

use super::errors::{error, ERR_NO_DELIVERY_SOURCE};
use super::flow_rows::{mapped_types, parent_issue_of};
use super::model::{MapPlanError, PlanNumber};
use crate::delivery::github::plan_reads::MapPlanCatalog;
use crate::delivery::source::{project_root, resolve_local, Resolved};
use crate::flow_delivery::{compute_delivery_state, TrackerFacts};
use crate::flow_validation::model::{FlowDocument, Kind};

/// MPR-FR-MYVF: one milestone item with its delivery state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FlowCatalogMilestone {
    pub number: PlanNumber,
    pub title: String,
    /// The delivery state of `FDL-flow-delivery.md`.
    pub state: String,
}

/// MPR-FR-MYVF: one item of the plan that is not a milestone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FlowCatalogIssue {
    pub number: PlanNumber,
    pub title: String,
    /// The parent item, where it is not a milestone.
    pub parent: Option<PlanNumber>,
}

/// MPR-FR-MYVF: the catalog of a Flow plan. A Flow has no Status option and no
/// label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FlowPlanCatalog {
    pub milestones: Vec<FlowCatalogMilestone>,
    pub types: Vec<String>,
    pub statuses: Vec<String>,
    pub labels: Option<Vec<String>>,
    pub issues: Vec<FlowCatalogIssue>,
}

/// MPR-FR-CTLG: the catalog of either source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum PlanCatalogAnswer {
    Github(MapPlanCatalog),
    File(FlowPlanCatalog),
}

/// MPR-FR-MYVF: the catalog of `doc`, with the delivery state of each item
/// from `state_of`. Pure.
pub fn flow_catalog(
    doc: &FlowDocument,
    settings: &crate::delivery::settings::DeliverySettings,
    state_of: impl Fn(&str) -> String,
) -> FlowPlanCatalog {
    FlowPlanCatalog {
        milestones: doc
            .items
            .iter()
            .filter(|i| i.kind == Kind::Milestone)
            .map(|m| FlowCatalogMilestone {
                number: m.id.as_str().into(),
                title: m.name.clone(),
                state: state_of(&m.id),
            })
            .collect(),
        types: mapped_types(settings),
        statuses: Vec::new(),
        labels: Some(Vec::new()),
        issues: doc
            .items
            .iter()
            .filter(|i| i.kind != Kind::Milestone)
            .map(|i| FlowCatalogIssue {
                number: i.id.as_str().into(),
                title: i.name.clone(),
                parent: parent_issue_of(doc, i).map(|p| p.id.as_str().into()),
            })
            .collect(),
    }
}

/// MPR-FR-CTLG: the catalog of the source of the open project. It refuses with
/// the source errors of MPR-FR-VMXC, and never with `source_changed`.
pub fn catalog_blocking<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<Option<FlowPlanCatalog>, MapPlanError> {
    let to_error = |e: crate::delivery::DeliveryError| error(&e.code, &e.message);
    let root = project_root(app).map_err(to_error)?;
    let (settings, resolved) = resolve_local(&root).map_err(to_error)?;
    match resolved {
        Resolved::Github { .. } => Ok(None),
        Resolved::None { .. } => {
            Err(error(ERR_NO_DELIVERY_SOURCE, "The project has no delivery source."))
        }
        Resolved::File { flow_id } => {
            let doc = crate::delivery::source::publish::read_valid_flow(&root, &flow_id)
                .map_err(to_error)?;
            let states = compute_delivery_state(app, &root, &doc, &TrackerFacts::new());
            let state_of = |id: &str| {
                states
                    .items
                    .iter()
                    .find(|s| s.item_id == id)
                    .and_then(|s| serde_json::to_value(s.state).ok())
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default()
            };
            Ok(Some(flow_catalog(&doc, &settings, state_of)))
        }
    }
}
