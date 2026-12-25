//! The operations of the HLD index on the open project (`HLI-hld-index.md`
//! HLI-FR-WQSZ, HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-KCYB, HLI-FR-XVSQ). Each one
//! reads the HLD files, the settings, and the plan, and writes nothing.

use std::time::Instant;

use tauri::{AppHandle, Runtime};

use crate::delivery::source::DeliverySource;
use crate::delivery::DeliveryError;
use crate::factory::settings::{project_root, read_record};
use crate::factory::FactoryError;
use crate::flow_delivery::ItemDeliveryState;
use crate::flow_validation::model::FlowDocument;
use crate::logging::{log_info, log_warn, Domain, LogBuffer};

use super::analysis::{gaps, trace, HldGaps, HldTrace, PlanView};
use super::index::read_index;
use super::{FactoryFacts, HldIndex};

fn from_delivery(error: DeliveryError) -> FactoryError {
    FactoryError::from_delivery(error)
}

/// HLI-FR-KCYB: log a refusal and return it. No record carries a feature
/// title or HLD text.
fn refuse<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    operation: &str,
    started: Instant,
    error: FactoryError,
) -> FactoryError {
    log_warn(
        app,
        buffer,
        &[Domain::Backend],
        "hld index operation refused",
        crate::log_fields! {
            "operation" => operation,
            "code" => &error.code,
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    error
}

/// HLI-FR-WQSZ: the index of the open project, with a record of each file
/// that could not be read.
fn index_of_project<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
) -> Result<HldIndex, FactoryError> {
    let root = project_root(app)?;
    let record = read_record(&root)?;
    let (index, unreadable) = read_index(&root, &record);
    if !unreadable.is_empty() {
        log_warn(
            app,
            buffer,
            &[Domain::Backend],
            "hld files could not be read",
            crate::log_fields! { "files" => unreadable.len() },
        );
    }
    Ok(index)
}

/// HLI-FR-RIGY: the plan of the delivery source (`DSR-delivery-source.md`)
/// with the delivery state of each item, or `None` where the project has no
/// delivery source. A GitHub plan is read as its load with `refresh` false
/// reads it.
pub fn read_plan<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<Option<(FlowDocument, Vec<ItemDeliveryState>)>, FactoryError> {
    let source = crate::delivery::source::resolve_source(app).map_err(from_delivery)?;
    match source {
        DeliverySource::None { .. } => Ok(None),
        DeliverySource::Github { .. } => {
            let plan =
                crate::delivery::github::load_plan_impl(app, false).map_err(from_delivery)?;
            Ok(Some((plan.document, plan.states)))
        }
        DeliverySource::File { flow_id, .. } => {
            let root = project_root(app)?;
            let doc = crate::delivery::source::publish::read_valid_flow(&root, &flow_id)
                .map_err(from_delivery)?;
            let states = crate::flow_delivery::compute_delivery_state(
                app,
                &root,
                &doc,
                &crate::flow_delivery::TrackerFacts::new(),
            );
            Ok(Some((doc, states.items)))
        }
    }
}

/// HLI-FR-WQSZ: `load_hld_index()` on the calling thread.
pub fn load_index_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
) -> Result<HldIndex, FactoryError> {
    let started = Instant::now();
    let op = "load_hld_index";
    let index = index_of_project(app, buffer).map_err(|e| refuse(app, buffer, op, started, e))?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld index loaded",
        crate::log_fields! {
            "files" => index.files.len(),
            "missing" => index.files.iter().filter(|f| f.missing).count(),
            "features" => index.feature_count(),
            "duplicates" => index.duplicates.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(index)
}

/// HLI-FR-YBBI: `load_hld_trace(feature_id)` on the calling thread.
pub fn load_trace_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    facts: &dyn FactoryFacts,
    feature_id: &str,
) -> Result<HldTrace, FactoryError> {
    let started = Instant::now();
    let op = "load_hld_trace";
    let fail = |e| refuse(app, buffer, op, started, e);
    let index = index_of_project(app, buffer).map_err(fail)?;
    let plan = read_plan(app).map_err(fail)?;
    let empty = FlowDocument::default();
    let (document, states) = match &plan {
        Some((d, s)) => (d, s.as_slice()),
        None => (&empty, &[][..]),
    };
    let found = trace(&index, &PlanView { document, states }, facts, feature_id).map_err(fail)?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld trace loaded",
        crate::log_fields! {
            "files" => index.files.len(),
            "features" => index.feature_count(),
            "items" => found.items.len(),
            "runs" => found.runs.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(found)
}

/// HLI-FR-KMWT, HLI-FR-XBRW: `load_hld_gaps()` on the calling thread.
pub fn load_gaps_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    facts: &dyn FactoryFacts,
) -> Result<HldGaps, FactoryError> {
    let started = Instant::now();
    let op = "load_hld_gaps";
    let fail = |e| refuse(app, buffer, op, started, e);
    let index = index_of_project(app, buffer).map_err(fail)?;
    let plan = read_plan(app).map_err(fail)?;
    let empty = FlowDocument::default();
    let (document, states) = match &plan {
        Some((d, s)) => (d, s.as_slice()),
        None => (&empty, &[][..]),
    };
    let root = project_root(app).map_err(fail)?;
    let links = super::specs::list_specification_links(app, &root);
    let shelf = read_record(&root).map_err(fail)?.shelf;
    let found = gaps(&index, &PlanView { document, states }, facts, &links).without_shelf(&shelf);
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld gaps loaded",
        crate::log_fields! {
            "files" => index.files.len(),
            "features" => index.feature_count(),
            "unplanned" => found.unplanned.len(),
            "specified" => found.specified.len(),
            "specifications" => links.len(),
            "off_hld_specifications" => found.off_hld_specifications.len(),
            "changed_since_planned" => found.changed_since_planned.len(),
            "off_hld" => found.off_hld.len(),
            "unknown_citations" => found.unknown_citations.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(found)
}
