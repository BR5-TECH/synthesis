//! The operations of `TCV-task-coverage.md`, over the snapshot of the
//! orchestrator and the file of the results.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::factory::error::ERR_NOT_A_FEATURE;
use crate::factory::hld::ChangeRequestRef;
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::events::emit_if_changed;
use crate::factory::orchestrator::fingerprint::{
    change_request_hash, openspec_change_text, stories_of, OPENSPEC_CHANGES,
};
use crate::factory::orchestrator::model::{FactoryItemKind, ItemStatus};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{home, lock_for, FactoryHome, UnpublishedChangeRequest};
use crate::factory::FactoryError;
use crate::flow_validation::model::{Item, Kind};
use crate::logging::LogBuffer;

use super::model::{
    ChangeRequestName, CoverageInput, CoverageReport, LastResult, NotJudged, Record, TaskCoverage,
};
use super::report::{accept, Sources};
use super::ticket::{read_ticket, Ticket};

/// TCV-FR-GSUO: the results, beside the Factory state.
const COVERAGE_FILE: &str = "coverage.json";
const COVERAGE_VERSION: u32 = 1;
/// TCV-FR-OBKM.
const ERR_STALE_BASIS: &str = "stale_basis";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct CoverageFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    results: Vec<Record>,
}

fn load(home: &FactoryHome) -> Result<CoverageFile, FactoryError> {
    let path = home.dir.path().join(COVERAGE_FILE);
    if !home.dir.is_file(&path) {
        return Ok(CoverageFile::default());
    }
    let text = home.dir.read_text(&path).map_err(|_| FactoryError::state_unavailable())?;
    serde_json::from_str(&text).map_err(|_| FactoryError::state_unavailable())
}

/// TCV-FR-GSUO: put the result in the place of the last one of the feature.
fn store(home: &FactoryHome, record: Record) -> Result<(), FactoryError> {
    let lock = lock_for(&format!("coverage:{}", home.project_key));
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut file = load(home)?;
    file.version = COVERAGE_VERSION;
    file.results.retain(|r| r.feature_id != record.feature_id);
    file.results.push(record);
    let text =
        serde_json::to_string_pretty(&file).map_err(|_| FactoryError::state_unavailable())?;
    home.dir
        .write_text_atomic(home.dir.path().join(COVERAGE_FILE), &text)
        .map_err(|_| FactoryError::state_unavailable())
}

/// TCV-FR-TKSR: the change requests of a feature, each with its item, and the
/// items that are not judged.
#[derive(Default)]
struct ChangeSet {
    requests: Vec<(ChangeRequestRef, Option<String>)>,
    not_judged: Vec<NotJudged>,
}

fn id_of(cr: &ChangeRequestRef) -> &str {
    match cr {
        ChangeRequestRef::Draft { draft_id } => draft_id,
        ChangeRequestRef::Openspec { change } => change,
    }
}

impl ChangeSet {
    fn add(&mut self, cr: ChangeRequestRef, item_id: Option<String>) {
        if !self.requests.iter().any(|(known, _)| *known == cr) {
            self.requests.push((cr, item_id));
        }
    }

    fn names(&self, snapshot: &Snapshot) -> Vec<ChangeRequestName> {
        let name = |cr: &ChangeRequestRef| match cr {
            ChangeRequestRef::Draft { draft_id } => {
                crate::drafts::read_draft_record(&snapshot.root, draft_id)
                    .map_or_else(|_| draft_id.clone(), |r| r.name)
            }
            ChangeRequestRef::Openspec { change } => change.clone(),
        };
        let requests = self.requests.iter();
        requests
            .map(|(cr, item_id)| ChangeRequestName {
                id: id_of(cr).to_string(),
                item_id: item_id.clone(),
                name: name(cr),
            })
            .collect()
    }

    /// TCV-FR-EPRR: the folders of the OpenSpec changes.
    fn folders(&self) -> impl Iterator<Item = String> + '_ {
        self.requests.iter().filter_map(|(cr, _)| match cr {
            ChangeRequestRef::Openspec { change } => Some(format!("{OPENSPEC_CHANGES}/{change}/")),
            ChangeRequestRef::Draft { .. } => None,
        })
    }
}

fn change_set(
    snapshot: &Snapshot,
    unpublished: &[UnpublishedChangeRequest],
    feature_id: &str,
) -> ChangeSet {
    let mut set = ChangeSet::default();
    let publishing =
        |item_id: &str| unpublished.iter().any(|u| u.item_id.as_deref() == Some(item_id));
    for item in &snapshot.view.items {
        let judged = matches!(item.kind, FactoryItemKind::Task | FactoryItemKind::Defect)
            && item.status != ItemStatus::Dropped;
        let Some(planned) = snapshot
            .plan
            .item(&item.item_id)
            .filter(|i| judged && i.parent_id.as_deref() == Some(feature_id))
        else {
            continue;
        };
        match &item.change_request {
            Some(cr) => set.add(cr.clone(), Some(item.item_id.clone())),
            // FOR-FR-JWAH: a task whose draft is not linked yet is that draft.
            None if publishing(&item.item_id) => {}
            None => set
                .not_judged
                .push(NotJudged { item_id: item.item_id.clone(), name: planned.name.clone() }),
        }
    }
    for u in unpublished.iter().filter(|u| u.feature_id == feature_id) {
        let cr = ChangeRequestRef::Draft { draft_id: u.draft_id.clone() };
        set.add(cr, u.item_id.clone());
    }
    set
}

/// TCV-FR-OPVQ.
fn basis_of(snapshot: &Snapshot, feature_id: &str, set: &ChangeSet) -> String {
    let kind = |cr: &ChangeRequestRef| match cr {
        ChangeRequestRef::Draft { .. } => "draft",
        ChangeRequestRef::Openspec { .. } => "openspec",
    };
    let hash = |cr: &ChangeRequestRef| change_request_hash(&snapshot.root, cr);
    let requests = set.requests.iter();
    let mut parts: Vec<String> =
        requests.map(|(cr, _)| format!("{}:{}:{}", kind(cr), id_of(cr), hash(cr))).collect();
    parts.extend(set.not_judged.iter().map(|n| format!("item:{}", n.item_id)));
    parts.sort();
    parts.insert(0, snapshot.fingerprints.get(feature_id).cloned().unwrap_or_default());
    crate::fs::sha256_bytes(parts.join("\n").as_bytes())
}

/// TCV-FR-OKRW: the text of a source, blank where it cannot be read.
fn source_text(snapshot: &Snapshot, set: &ChangeSet, id: &str) -> String {
    let root = &snapshot.root;
    match set.requests.iter().map(|(cr, _)| cr).find(|cr| id_of(cr) == id) {
        Some(ChangeRequestRef::Draft { draft_id }) => {
            crate::drafts::read_draft_prompt(root, draft_id).map(|p| p.content).unwrap_or_default()
        }
        Some(ChangeRequestRef::Openspec { change }) => openspec_change_text(root, change),
        None => crate::fs::resolve_under(root.path(), id)
            .ok()
            .and_then(|path| root.read_text(path).ok())
            .unwrap_or_default(),
    }
}

fn feature<'a>(snapshot: &'a Snapshot, feature_id: &str) -> Result<&'a Item, FactoryError> {
    let item = snapshot.plan.item(feature_id).ok_or_else(FactoryError::unknown_item)?;
    if item.kind != Kind::Feature {
        return Err(FactoryError::new(ERR_NOT_A_FEATURE, "The item is not a feature."));
    }
    Ok(item)
}

/// TCV-FR-YUSN: whether the plan still waits for the feature.
fn is_live(snapshot: &Snapshot, feature_id: &str) -> bool {
    snapshot.plan.item(feature_id).is_some_and(|i| i.kind == Kind::Feature)
        && !snapshot.view.status(feature_id).is_some_and(ItemStatus::is_finished)
}

fn ticket_of(snapshot: &Snapshot, item: &Item) -> (Ticket, Option<String>) {
    let stories = stories_of(&snapshot.root, &snapshot.plan.source, item);
    (read_ticket(&stories.text), stories.path)
}

/// TCV contract surface: `read_coverage_input(feature_id)`.
pub fn read_input<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
) -> Result<CoverageInput, FactoryError> {
    let op = Op::start(app, buffer, "read_coverage_input");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let item = feature(&snapshot, feature_id)?;
        let (ticket, _) = ticket_of(&snapshot, item);
        let set = change_set(&snapshot, &snapshot.unpublished(), feature_id);
        let basis = basis_of(&snapshot, feature_id, &set);
        let last = load(&snapshot.home)?.results.into_iter().find(|r| r.feature_id == feature_id);
        Ok(CoverageInput {
            feature_id: feature_id.to_string(),
            name: item.name.clone(),
            cut: ticket.cut,
            missing: ticket.missing,
            unread: ticket.unread,
            requirements: ticket.requirements,
            change_requests: set.names(&snapshot),
            not_judged: set.not_judged,
            last: last.map(|r| LastResult {
                status: r.status,
                old: r.basis != basis,
                open: r.open(),
            }),
            basis,
        })
    };
    let input: CoverageInput = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "feature_id" => feature_id,
        "requirements" => input.requirements.len(),
        "change_requests" => input.change_requests.len(),
    });
    Ok(input)
}

/// Why a report was not stored.
#[derive(Debug)]
pub enum RecordError {
    Factory(FactoryError),
    /// TCV-FR-OBKM.
    StaleBasis,
    /// TCV-FR-DOPS: each problem of the report.
    BadReport(Vec<String>),
}

impl From<FactoryError> for RecordError {
    fn from(error: FactoryError) -> Self {
        RecordError::Factory(error)
    }
}

/// TCV-FR-OBKM to TCV-FR-UNQH, TCV-FR-GSUO, TCV-FR-XPHA:
/// `record_task_coverage(feature_id, report)`.
pub fn record_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    feature_id: &str,
    agent: &str,
    report: CoverageReport,
) -> Result<TaskCoverage, RecordError> {
    let op = Op::start(app, buffer, "record_task_coverage");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let item = feature(&snapshot, feature_id)?;
        let (ticket, path) = ticket_of(&snapshot, item);
        let set = change_set(&snapshot, &snapshot.unpublished(), feature_id);
        let basis = basis_of(&snapshot, feature_id, &set);
        if report.basis.trim() != basis {
            return Err(RecordError::StaleBasis);
        }
        let specifications: HashSet<String> =
            crate::factory::hld::specs::list_specification_links(app, &snapshot.root)
                .into_iter()
                .map(|link| link.path)
                .collect();
        let names = set.names(&snapshot);
        let from = Sources {
            change_requests: &names,
            not_judged: &set.not_judged,
            specifications: &specifications,
            text: &|id| source_text(&snapshot, &set, id),
        };
        let accepted = accept(&ticket, report, &from).map_err(RecordError::BadReport)?;
        let record = Record {
            feature_id: feature_id.to_string(),
            basis: basis.clone(),
            status: accepted.status,
            at: crate::notes::now_rfc3339(),
            agent: agent.to_string(),
            requirements: accepted.requirements,
            other: accepted.other,
            unused: accepted.unused,
            missing: ticket.missing,
            unread: ticket.unread,
            rests_on: path.into_iter().chain(set.folders()).collect(),
        };
        store(&snapshot.home, record.clone())?;
        // TCV-FR-XPHA: the statuses do not change, so the event is forced.
        emit_if_changed(app, &snapshot, true);
        Ok(shown(record, set, names, &basis))
    };
    match run() {
        Ok(result) => {
            op.done(crate::log_fields! {
                "feature_id" => feature_id,
                "status" => result.status.as_str(),
                "answers" => result.requirements.len() + result.other.len(),
                "gaps" => result.gaps(),
                "unused" => result.unused.len(),
            });
            Ok(result)
        }
        Err(error) => {
            let logged = match &error {
                RecordError::Factory(e) => e.clone(),
                RecordError::StaleBasis => FactoryError::new(ERR_STALE_BASIS, ""),
                RecordError::BadReport(_) => FactoryError::new("bad_report", ""),
            };
            op.refuse(logged);
            Err(error)
        }
    }
}

/// TCV contract surface `TaskCoverage`: a result with the names of now.
fn shown(
    record: Record,
    set: ChangeSet,
    names: Vec<ChangeRequestName>,
    basis: &str,
) -> TaskCoverage {
    let named = |id: &String| {
        record.unused.contains(id)
            || record.requirements.iter().any(|a| a.checked.sources.contains(id))
            || record.other.iter().any(|o| o.checked.sources.contains(id))
    };
    TaskCoverage {
        old: record.basis != basis,
        change_requests: names.into_iter().filter(|c| named(&c.id)).collect(),
        not_judged: set.not_judged,
        feature_id: record.feature_id,
        status: record.status,
        at: record.at,
        agent: record.agent,
        requirements: record.requirements,
        other: record.other,
        unused: record.unused,
        missing: record.missing,
        unread: record.unread,
    }
}

/// TCV-FR-YUSN: `load_task_coverage()`.
pub fn load_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<Vec<TaskCoverage>, FactoryError> {
    let op = Op::start(app, buffer, "load_task_coverage");
    let run = || {
        crate::factory::settings::project_root(app)?;
        let stored = load(&home(app)?)?.results;
        if stored.is_empty() {
            return Ok(Vec::new());
        }
        let snapshot = Snapshot::take(app, effects)?;
        let unpublished = snapshot.unpublished();
        let mut results = Vec::new();
        for item in &snapshot.plan.document.items {
            let found = stored.iter().find(|r| r.feature_id == item.id);
            let Some(record) = found.filter(|r| is_live(&snapshot, &r.feature_id)) else {
                continue;
            };
            let set = change_set(&snapshot, &unpublished, &item.id);
            let basis = basis_of(&snapshot, &item.id, &set);
            let names = set.names(&snapshot);
            results.push(shown(record.clone(), set, names, &basis));
        }
        Ok(results)
    };
    let results: Vec<TaskCoverage> = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "results" => results.len(),
        "old" => results.iter().filter(|r| r.old).count(),
    });
    Ok(results)
}

/// TCV-FR-XPHA: the features whose result is old. A file that cannot be read
/// gives none: the operations of this module report it.
pub fn old_results(snapshot: &Snapshot) -> Vec<String> {
    let stored = load(&snapshot.home).map(|f| f.results).unwrap_or_default();
    if stored.is_empty() {
        return Vec::new();
    }
    let unpublished = snapshot.unpublished();
    let mut old: Vec<String> = stored
        .into_iter()
        .filter(|r| is_live(snapshot, &r.feature_id))
        .filter(|r| {
            let set = change_set(snapshot, &unpublished, &r.feature_id);
            r.basis != basis_of(snapshot, &r.feature_id, &set)
        })
        .map(|r| r.feature_id)
        .collect();
    old.sort();
    old
}

/// TCV-FR-EPRR: whether a result rests on one of the changed paths.
pub fn rests_on_any<R: Runtime>(app: &AppHandle<R>, changed: &[String]) -> bool {
    let candidate =
        |p: &String| p.starts_with("openspec/changes/") || p.to_ascii_lowercase().ends_with(".md");
    if !changed.iter().any(candidate) {
        return false;
    }
    let Ok(file) = home(app).and_then(|home| load(&home)) else { return false };
    file.results.iter().flat_map(|r| &r.rests_on).any(|on| {
        changed.iter().any(|path| if on.ends_with('/') { path.starts_with(on) } else { path == on })
    })
}
