//! The operations of the HLD index on the open project (`HLI-hld-index.md`
//! HLI-FR-WQSZ, HLI-FR-YBBI, HLI-FR-KMWT, HLI-FR-LWSD, HLI-FR-PFNE,
//! HLI-FR-KCYB, HLI-FR-XVSQ). No one of them changes the HLD, the plan, or a
//! ticket: the writes go to the HLD store alone.

use std::time::Instant;

use tauri::{AppHandle, Runtime};

use crate::delivery::source::DeliverySource;
use crate::delivery::DeliveryError;
use crate::factory::settings::{project_root, read_record};
use crate::factory::FactoryError;
use crate::flow_delivery::ItemDeliveryState;
use crate::flow_validation::model::FlowDocument;
use crate::logging::{log_info, log_warn, Domain, LogBuffer};
use crate::project_settings::factory_settings::ShelfEntry;

use super::analysis::{gaps, trace, HldGaps, HldTrace, PlanView};
use super::index::read_index;
use super::links::{is_requirement_id, refs_of};
use super::store::{self, link_key, CheckFinding, PartDecision};
use super::{report, FactoryFacts, HldIndex, HLD_INDEX_CHANGED};
use crate::fs::RootFs;
use crate::project_scope::events::EmitToProject as _;

fn from_delivery(error: DeliveryError) -> FactoryError {
    FactoryError::from_delivery(error)
}

/// HLI-FR-KCYB: log a refusal and return it. No record carries a title or HLD
/// text.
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
            "parts" => index.part_count(),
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
            "parts" => index.part_count(),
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
    let shelf = read_record(&root).map_err(fail)?.shelf;
    let found = gaps_with_store(
        app,
        buffer,
        &root.synthesis_root(),
        &index,
        &PlanView { document, states },
        facts,
        &shelf,
    )
    .map_err(fail)?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld gaps loaded",
        crate::log_fields! {
            "files" => index.files.len(),
            "parts" => index.part_count(),
            "unplanned" => found.unplanned.len(),
            "linked" => found.linked.len(),
            "findings" => found.findings.len(),
            "changed_since_planned" => found.changed_since_planned.len(),
            "off_hld" => found.off_hld.len(),
            "unknown_citations" => found.unknown_citations.len(),
            "ms" => started.elapsed().as_millis() as u64,
        },
    );
    Ok(found)
}

/// The gap analysis with the store of `storage`. HLI-FR-AOLT: it records the
/// baseline of each link that it sees for the first time. A write that fails is
/// logged and changes no answer.
pub fn gaps_with_store<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    storage: &RootFs,
    index: &HldIndex,
    plan: &PlanView<'_>,
    facts: &dyn FactoryFacts,
    shelf: &[ShelfEntry],
) -> Result<HldGaps, FactoryError> {
    let held = store::load(storage)?;
    let (found, fresh) = gaps(index, plan, facts, &held, shelf);
    if !fresh.is_empty() {
        let written = store::update(storage, |held| {
            for (key, hash) in fresh {
                held.links.entry(key).or_insert(hash);
            }
            Ok(())
        });
        if let Err(e) = written {
            log_warn(
                app,
                buffer,
                &[Domain::Backend],
                "hld link baselines not written",
                crate::log_fields! { "code" => &e.code },
            );
        }
    }
    Ok(found)
}

/// The storage root of the open project, where the HLD store is.
fn storage_of<R: Runtime>(app: &AppHandle<R>) -> Result<RootFs, FactoryError> {
    Ok(project_root(app)?.synthesis_root())
}

/// Emit `"hld index changed"` after a write of the store (HLI-FR-LDDU).
fn announce<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit_project(HLD_INDEX_CHANGED, serde_json::json!({}));
}

/// HLI-FR-LWSD: `decide_hld_part(part, decision)` on the calling thread.
pub fn decide_part_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    part: &str,
    decision: Option<PartDecision>,
) -> Result<(), FactoryError> {
    let started = Instant::now();
    let op = "decide_hld_part";
    let fail = |e| refuse(app, buffer, op, started, e);
    let index = index_of_project(app, buffer).map_err(fail)?;
    // A removal also takes the name of a part that the HLD does not hold now.
    let name = match index.resolve(part) {
        Some((_, found)) => found.key.clone(),
        None if decision.is_none() => part.to_string(),
        None => return Err(fail(FactoryError::unknown_feature())),
    };
    let storage = storage_of(app).map_err(fail)?;
    store::update(&storage, |held| {
        // A decision under an earlier name of the part, as `<section> >
        // <title>`, gives way to this one.
        held.decisions
            .retain(|d| !index.resolve(&d.part).is_some_and(|(_, found)| found.key == name));
        held.decide(&name, decision);
        Ok(())
    })
    .map_err(fail)?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld part decided",
        crate::log_fields! { "removed" => decision.is_none() },
    );
    announce(app);
    Ok(())
}

/// HLI-FR-PFNE: `report_hld_check`. Answers the count of findings.
pub fn report_check_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    scope: Option<&str>,
    findings: Vec<CheckFinding>,
) -> Result<usize, FactoryError> {
    let started = Instant::now();
    let op = "report_hld_check";
    let fail = |e| refuse(app, buffer, op, started, e);
    let index = index_of_project(app, buffer).map_err(fail)?;
    let storage = storage_of(app).map_err(fail)?;
    let count = findings.len();
    let now = crate::notes::now_rfc3339();
    store::update(&storage, |held| report::record(held, &index, scope, findings, &now))
        .map_err(fail)?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "hld check recorded",
        crate::log_fields! { "findings" => count, "whole" => scope.is_none() },
    );
    announce(app);
    Ok(count)
}

/// HLI-FR-AOLT: the author confirmed the link of `item_id` to the parts that
/// `entries` name, so their text now is the baseline. A failure is logged and
/// changes nothing else.
pub fn confirm_links<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    item_id: &str,
    entries: &[String],
) {
    let written = index_of_project(app, buffer).and_then(|index| {
        let (found, _) = index.cited(entries);
        store::update(&storage_of(app)?, |held| {
            for (_, part) in index.parts().filter(|(_, p)| found.contains(&p.key)) {
                held.links.insert(link_key(item_id, &part.key), part.text_hash.clone());
            }
            Ok(())
        })
    });
    match written {
        Ok((_, true)) => announce(app),
        Ok(_) => {}
        Err(e) => log_warn(
            app,
            buffer,
            &[Domain::Backend],
            "hld link baselines not written",
            crate::log_fields! { "code" => &e.code },
        ),
    }
}

/// The number of a requirement ID of the form `RQ-<n>`.
fn requirement_number(token: &str) -> Option<u64> {
    token.strip_prefix("RQ-")?.parse().ok()
}

/// The highest requirement number in `text`.
pub fn highest_requirement(text: &str) -> u64 {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|t| is_requirement_id(t))
        .filter_map(requirement_number)
        .max()
        .unwrap_or_default()
}

/// The text of each task of the project.
fn task_texts(root: &RootFs) -> impl Iterator<Item = String> + '_ {
    crate::tasks::task_locations(root)
        .into_iter()
        .flat_map(|(_, dir)| {
            let files = dir.join("files");
            let entries = root.list_dir(&files).unwrap_or_default();
            entries.into_iter().map(move |entry| files.join(entry.name))
        })
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .filter_map(move |path| root.read_text(&path).ok())
}

/// HLI-FR-CEQV: `count` new requirement IDs, higher than each one that the
/// store gave and that an HLD file, a specification, a plan item, or a task
/// holds.
pub fn next_requirement_ids<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    count: u64,
) -> Result<Vec<String>, FactoryError> {
    let started = Instant::now();
    let op = "next_requirement_ids";
    let fail = |e| refuse(app, buffer, op, started, e);
    let root = project_root(app).map_err(fail)?;
    let record = read_record(&root).map_err(fail)?;
    let specifications = super::specs::list_specification_links(app, &root);
    let paths = super::index::hld_paths(&root, &record)
        .into_iter()
        .chain(specifications.into_iter().map(|s| s.path));
    let mut highest = paths
        .filter_map(|path| root.read_text(&path).ok())
        .chain(task_texts(&root))
        .map(|text| highest_requirement(&text))
        .max()
        .unwrap_or_default();
    // A plan that does not read leaves the store and the files as the sources.
    if let Ok(Some((document, states))) = read_plan(app) {
        let entries = states.iter().flat_map(|s| s.hld.iter());
        let cited = entries.flat_map(|e| refs_of(e));
        let numbers = cited.filter_map(|r| requirement_number(r.text()));
        highest = highest.max(numbers.max().unwrap_or_default());
        let texts = document.items.iter().filter_map(|i| i.description.as_deref());
        highest = highest.max(texts.map(highest_requirement).max().unwrap_or_default());
    }
    let storage = storage_of(app).map_err(fail)?;
    let (first, _) = store::update(&storage, |held| {
        let first = held.last_requirement.max(highest) + 1;
        held.last_requirement = first + count - 1;
        Ok(first)
    })
    .map_err(fail)?;
    log_info(
        app,
        buffer,
        &[Domain::Backend],
        "requirement ids given",
        crate::log_fields! { "count" => count },
    );
    Ok((first..first + count).map(|n| format!("RQ-{n}")).collect())
}
