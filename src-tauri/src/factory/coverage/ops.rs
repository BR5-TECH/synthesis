//! The operations of `TCV-task-coverage.md`, over the snapshot of the
//! orchestrator and the file of the results.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::factory::error::ERR_NOT_A_FEATURE;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::events::emit_if_changed;
use crate::factory::orchestrator::fingerprint::{
    openspec_change_text, stories_of, task_text_hash, OPENSPEC_CHANGES,
};
use crate::factory::orchestrator::model::{FactoryItemKind, ItemStatus};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{home, lock_for, FactoryHome, UnpublishedTask};
use crate::factory::FactoryError;
use crate::flow_validation::model::{Item, Kind};
use crate::logging::LogBuffer;

use super::model::{
    Basis, CoverageInput, CoverageReport, LastResult, NotJudged, Record, TaskCoverage, TaskName,
};
use super::report::{accept, quote_stands, Sources};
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
    #[serde(default, deserialize_with = "readable")]
    results: Vec<Record>,
}

/// TCV-FR-GSUO: a result of another version that cannot be read is no result, so
/// one of them never hides the others.
fn readable<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Record>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(from)?;
    Ok(all.into_iter().filter_map(|result| serde_json::from_value(result).ok()).collect())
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

/// TCV-FR-TKSR: the tasks of a feature, each with its item, and the
/// items that are not judged.
struct Request {
    task_text: TaskText,
    item_id: Option<String>,
    /// TCV-FR-YRVD: the work is merged, so its text can change with no effect.
    merged: bool,
}

#[derive(Default)]
struct TaskSet {
    requests: Vec<Request>,
    not_judged: Vec<NotJudged>,
}

fn id_of(task_text: &TaskText) -> &str {
    match task_text {
        TaskText::Task { task_id } => task_id,
        TaskText::Openspec { change } => change,
    }
}

fn kind_of(task_text: &TaskText) -> &'static str {
    match task_text {
        TaskText::Task { .. } => "task",
        TaskText::Openspec { .. } => "openspec",
    }
}

/// The key of a text in a stored result, with the stored word of
/// PVC-FR-ODXM.
fn key_of(task_text: &TaskText) -> String {
    let kind = match task_text {
        TaskText::Task { .. } => "draft",
        TaskText::Openspec { .. } => "openspec",
    };
    format!("{kind}:{}", id_of(task_text))
}

impl TaskSet {
    fn add(&mut self, task_text: TaskText, item_id: Option<String>, merged: bool) {
        if !self.requests.iter().any(|r| r.task_text == task_text) {
            self.requests.push(Request { task_text, item_id, merged });
        }
    }

    fn names(&self, snapshot: &Snapshot) -> Vec<TaskName> {
        let name = |task_text: &TaskText| match task_text {
            TaskText::Task { task_id } => crate::tasks::read_task_record(&snapshot.root, task_id)
                .map_or_else(|_| task_id.clone(), |r| r.name),
            TaskText::Openspec { change } => change.clone(),
        };
        let requests = self.requests.iter();
        requests
            .map(|r| TaskName {
                id: id_of(&r.task_text).to_string(),
                kind: kind_of(&r.task_text),
                item_id: r.item_id.clone(),
                name: name(&r.task_text),
            })
            .collect()
    }

    /// TCV-FR-EPRR: the folders of the OpenSpec changes.
    fn folders(&self) -> impl Iterator<Item = String> + '_ {
        self.requests.iter().filter_map(|r| match &r.task_text {
            TaskText::Openspec { change } => Some(format!("{OPENSPEC_CHANGES}/{change}/")),
            TaskText::Task { .. } => None,
        })
    }
}

fn change_set(snapshot: &Snapshot, unpublished: &[UnpublishedTask], feature_id: &str) -> TaskSet {
    let mut set = TaskSet::default();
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
        match &item.task_text {
            Some(task_text) => {
                let merged = item.status == ItemStatus::Merged;
                set.add(task_text.clone(), Some(item.item_id.clone()), merged)
            }
            // FOR-FR-JWAH: a task whose task is not linked yet is that task.
            None if publishing(&item.item_id) => {}
            None => set
                .not_judged
                .push(NotJudged { item_id: item.item_id.clone(), name: planned.name.clone() }),
        }
    }
    for u in unpublished.iter().filter(|u| u.feature_id == feature_id) {
        let task_text = TaskText::Task { task_id: u.task_id.clone() };
        set.add(task_text, u.item_id.clone(), false);
    }
    set
}

/// TCV-FR-OPVQ.
fn basis_of(snapshot: &Snapshot, feature_id: &str, set: &TaskSet) -> Basis {
    let hash = |task_text: &TaskText| task_text_hash(&snapshot.root, task_text);
    let requests = set.requests.iter().map(|r| (key_of(&r.task_text), hash(&r.task_text)));
    let not_judged = set.not_judged.iter().map(|n| (format!("item:{}", n.item_id), String::new()));
    Basis {
        ticket: snapshot.fingerprints.get(feature_id).cloned().unwrap_or_default(),
        parts: requests.chain(not_judged).collect(),
    }
}

/// TCV-FR-YRVD: whether a text that the result rests on changed. The text of a
/// merged task does not count, because its run and its archive change
/// it. A specification counts while a quote of the result stands in it.
fn is_old(snapshot: &Snapshot, set: &TaskSet, record: &Record) -> bool {
    let now = basis_of(snapshot, &record.feature_id, set);
    let merged: HashSet<String> =
        set.requests.iter().filter(|r| r.merged).map(|r| key_of(&r.task_text)).collect();
    let same = |(key, hash): (&String, &String)| {
        now.parts.get(key).is_some_and(|h| h == hash || merged.contains(key))
    };
    if record.basis.ticket != now.ticket
        || record.basis.parts.len() != now.parts.len()
        || !record.basis.parts.iter().all(same)
    {
        return true;
    }
    let is_request = |id: &String| set.requests.iter().any(|r| id_of(&r.task_text) == id);
    let checked = record.requirements.iter().map(|a| &a.checked);
    checked.chain(record.other.iter().map(|o| &o.checked)).any(|c| {
        let gone = |id: &&String| !is_request(id) && source_text(snapshot, set, id).is_empty();
        c.sources.iter().any(|id| gone(&id))
            || !c.sources.iter().all(is_request)
                && !c
                    .sources
                    .iter()
                    .any(|id| quote_stands(&c.evidence, &source_text(snapshot, set, id)))
    })
}

/// TCV-FR-OKRW: the text of a source, blank where it cannot be read. A change
/// that is archived keeps its text in the archive.
fn source_text(snapshot: &Snapshot, set: &TaskSet, id: &str) -> String {
    let root = &snapshot.root;
    match set.requests.iter().map(|r| &r.task_text).find(|task_text| id_of(task_text) == id) {
        Some(TaskText::Task { task_id }) => {
            crate::tasks::read_task_prompt(root, task_id).map(|p| p.content).unwrap_or_default()
        }
        Some(TaskText::Openspec { change }) => {
            let text = openspec_change_text(root, change);
            match crate::openspec::change::archived_as(root, change) {
                Some(folder) if text.is_empty() => {
                    openspec_change_text(root, &format!("archive/{folder}"))
                }
                _ => text,
            }
        }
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

/// TCV-FR-UKYS: the ticket, and the path of its stories file. The description of a
/// Flow feature that has such a file is a part of the ticket too.
fn ticket_of(snapshot: &Snapshot, item: &Item) -> (Ticket, Option<String>) {
    let stories = stories_of(&snapshot.root, &snapshot.plan.source, item);
    let text = match (&stories.path, &item.description) {
        (Some(_), Some(description)) => format!("{description}\n\n{}", stories.text),
        _ => stories.text,
    };
    (read_ticket(&text), stories.path)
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
            requirements: ticket.requirements,
            last: last.map(|r| LastResult {
                status: r.status,
                old: is_old(&snapshot, &set, &r),
                open: r.open(),
            }),
            tasks: set.names(&snapshot),
            not_judged: set.not_judged,
            basis: basis.token(),
        })
    };
    let input: CoverageInput = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "feature_id" => feature_id,
        "requirements" => input.requirements.len(),
        "tasks" => input.tasks.len(),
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
        if report.basis.trim() != basis.token() {
            return Err(RecordError::StaleBasis);
        }
        let specifications: HashSet<String> =
            crate::factory::hld::specs::list_specification_links(app, &snapshot.root)
                .into_iter()
                .map(|link| link.path)
                .collect();
        let names = set.names(&snapshot);
        let from = Sources {
            tasks: &names,
            not_judged: &set.not_judged,
            specifications: &specifications,
            text: &|id| source_text(&snapshot, &set, id),
        };
        let accepted = accept(&ticket, report, &from).map_err(RecordError::BadReport)?;
        // TCV-FR-EPRR: the specifications that an answer names.
        let all = accepted.requirements.iter().map(|a| &a.checked);
        let all = all.chain(accepted.other.iter().map(|o| &o.checked));
        let mut cited: Vec<String> = all.flat_map(|c| c.sources.clone()).collect();
        cited.retain(|id| specifications.contains(id));
        cited.sort();
        cited.dedup();
        let record = Record {
            feature_id: feature_id.to_string(),
            basis,
            status: accepted.status,
            at: crate::notes::now_rfc3339(),
            agent: agent.to_string(),
            requirements: accepted.requirements,
            other: accepted.other,
            unused: accepted.unused,
            rests_on: path.into_iter().chain(set.folders()).chain(cited).collect(),
        };
        store(&snapshot.home, record.clone())?;
        // TCV-FR-XPHA: the statuses do not change, so the event is forced.
        emit_if_changed(app, &snapshot, true);
        Ok(shown(record, set, names, false))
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
fn shown(record: Record, set: TaskSet, names: Vec<TaskName>, old: bool) -> TaskCoverage {
    let named = |id: &String| {
        record.unused.contains(id)
            || record.requirements.iter().any(|a| a.checked.sources.contains(id))
            || record.other.iter().any(|o| o.checked.sources.contains(id))
    };
    TaskCoverage {
        old,
        tasks: names.into_iter().filter(|c| named(&c.id)).collect(),
        not_judged: set.not_judged,
        feature_id: record.feature_id,
        status: record.status,
        at: record.at,
        agent: record.agent,
        requirements: record.requirements,
        other: record.other,
        unused: record.unused,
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
            let old = is_old(&snapshot, &set, record);
            let names = set.names(&snapshot);
            results.push(shown(record.clone(), set, names, old));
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
            is_old(snapshot, &set, r)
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
