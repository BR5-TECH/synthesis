//! DIB-FR-RPGJ, DIB-FR-YWOK, DIB-FR-IJHY, DIB-FR-VUWC, DIB-FR-ECNU:
//! `list_factory_inbox` and `"factory inbox changed"`. The sources are read
//! from the machine, so the list answers with no network request beyond what
//! the plan read needs.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::FactoryError;
use crate::logging::{log_warn, Domain, LogBuffer, BUFFER};
use crate::project_scope::events::EmitToProject as _;

use super::adapters::{self, AdapterInputs};
use super::assemble::{assemble, AdapterReport, Assembled, Reads};
use super::model::{InboxInputs, InboxItem};
use super::reads;

/// DIB-FR-YWOK: `"factory inbox changed"`, payload `{ count }`.
pub const FACTORY_INBOX_CHANGED: &str = "factory-inbox-changed";

/// DIB-FR-VUWC: the message of the record of an adapter that did not read.
pub const ADAPTER_FAILED: &str = "factory inbox adapter failed";

#[derive(Clone, Serialize)]
struct InboxChanged {
    count: usize,
}

/// DIB-FR-RPGJ, DIB-FR-YAIQ: the inbox of the snapshot, and what each
/// adapter did to make it.
pub fn assembled_of<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> Assembled {
    let mut read = Reads::default();
    let hunks = read.timed(adapters::HLD, || reads::hld(app, snapshot)).unwrap_or_default();
    let proposals = read
        .timed(adapters::APPROVALS, || reads::plan_proposals(app, snapshot))
        .unwrap_or_default();
    let live = read
        .timed(adapters::RUN_QUESTIONS, || reads::live_questions(app, snapshot))
        .unwrap_or_default();
    let entries =
        read.timed(adapters::FOLLOW_UPS, || reads::run_entries(app, snapshot)).unwrap_or_default();
    let requests =
        read.timed(adapters::INTAKE, || reads::waiting_requests(app)).unwrap_or_default();
    let conflicts = read.timed(adapters::CONFLICTS, || reads::conflicts(app)).unwrap_or_default();
    let drift = read.timed(adapters::DRIFT, || reads::drift(snapshot)).unwrap_or_default();
    let reads::Tasks { instants, archived, open_titles } = reads::tasks_and_titles(snapshot);
    let now = crate::notes::now_rfc3339();
    let unpublished = snapshot.unpublished();
    let inputs = InboxInputs {
        document: &snapshot.plan.document,
        items: &snapshot.view.items,
        store: &snapshot.store,
        runs: &snapshot.runs,
        pause: snapshot.store.pause.as_ref(),
        reached: &snapshot.reached,
        plan_proposals: &proposals,
        hunks: &hunks,
        queue_proposals: &snapshot.store.queue_proposals,
        focus_proposal: snapshot.store.focus_proposal.as_ref(),
        focus_items: snapshot.settings.focus.as_ref().map_or(&[], |f| f.item_ids.as_slice()),
        unpublished: &unpublished,
        task_instants: &instants,
        archived_tasks: &archived,
        open_titles: &open_titles,
        now: &now,
    };
    let sources = AdapterInputs {
        base: &inputs,
        live_questions: &live,
        run_entries: &entries,
        waiting_requests: &requests,
        conflicts: conflicts.as_ref(),
        drift: &drift,
    };
    assemble(&sources, &read)
}

/// DIB-FR-RPGJ: the inbox of the snapshot.
pub fn inbox_of<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> Vec<InboxItem> {
    assembled_of(app, snapshot).items
}

/// DIB-FR-VUWC: the fields of the record of one adapter that did not read.
/// They name the adapter and the error kind, and no item.
fn fault_fields(report: &AdapterReport) -> Option<crate::logging::Fields> {
    let kind = report.fault?;
    Some(crate::log_fields! { "adapter" => report.name, "error_kind" => kind })
}

/// DIB-FR-IJHY: the prefix of the field of the duration of one adapter.
pub const ADAPTER_MS_PREFIX: &str = "ms_";

/// DIB-FR-IJHY: the count of items of each kind, the count of all items, and
/// the duration of each adapter.
fn counts(assembled: &Assembled) -> BTreeMap<String, serde_json::Value> {
    let mut map: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for item in &assembled.items {
        let entry = map.entry(item.kind.as_str().to_string()).or_insert(0.into());
        *entry = (entry.as_u64().unwrap_or(0) + 1).into();
    }
    map.insert("items".into(), assembled.items.len().into());
    // LGC-FR-04: the fields are flat, so each adapter has a field of its own.
    for report in &assembled.reports {
        let ms = report.duration.as_millis() as u64;
        map.insert(format!("{ADAPTER_MS_PREFIX}{}", report.name), ms.into());
    }
    map
}

/// DIB-FR-RPGJ: `list_factory_inbox()`.
pub fn list_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<Vec<InboxItem>, FactoryError> {
    let op = Op::start(app, buffer, "list_factory_inbox");
    let snapshot = Snapshot::take(app, effects).map_err(|e| op.refuse(e))?;
    let assembled = assembled_of(app, &snapshot);
    for fields in assembled.reports.iter().filter_map(fault_fields) {
        op.note(ADAPTER_FAILED, fields);
    }
    op.done(counts(&assembled));
    Ok(assembled.items)
}

/// What the list says for DIB-FR-YWOK: each field of each item, less the
/// instant of an item that waits since the call.
fn signature(items: &[InboxItem]) -> Vec<InboxItem> {
    items.iter().map(|i| InboxItem { since: String::new(), ..i.clone() }).collect()
}

/// DIB-FR-YWOK: emit `"factory inbox changed"` where the list differs from
/// the list of the last emission of the project.
pub fn emit_if_changed<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> bool {
    type Last = Mutex<HashMap<String, Vec<InboxItem>>>;
    static LAST: OnceLock<Last> = OnceLock::new();
    let assembled = assembled_of(app, snapshot);
    for fields in assembled.reports.iter().filter_map(fault_fields) {
        log_warn(app, &BUFFER, &[Domain::Backend], ADAPTER_FAILED, fields);
    }
    let items = assembled.items;
    let now = signature(&items);
    let changed = {
        let mut map = LAST
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let changed = map.get(&snapshot.home.project_key) != Some(&now);
        map.insert(snapshot.home.project_key.clone(), now);
        changed
    };
    if changed {
        let _ = app.emit_project(FACTORY_INBOX_CHANGED, InboxChanged { count: items.len() });
    }
    changed
}
