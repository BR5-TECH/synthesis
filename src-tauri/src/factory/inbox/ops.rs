//! DIB-FR-RPGJ, DIB-FR-YWOK, DIB-FR-IJHY, DIB-FR-ECNU: `list_factory_inbox`
//! and `"factory inbox changed"`. The sources are read from the machine, so
//! the list answers with no network request beyond what the plan read needs.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::factory::hld::analysis::{gaps, PlanView};
use crate::factory::hld::index::read_index;
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::FactoryError;
use crate::fs::RootFs;
use crate::logging::LogBuffer;
use crate::project::OpenProject as _;
use crate::project_scope::events::EmitToProject as _;

use super::model::{derive, GapFact, HunkFact, InboxInputs, InboxItem, PlanProposalFact};

/// DIB-FR-YWOK: `"factory inbox changed"`, payload `{ count }`.
pub const FACTORY_INBOX_CHANGED: &str = "factory-inbox-changed";

#[derive(Clone, Serialize)]
struct InboxChanged {
    count: usize,
}

/// DIB-FR-OSKZ: each plan proposal of the project that holds a waiting row.
fn plan_proposals(store: &RootFs) -> Vec<PlanProposalFact> {
    let Ok(dir) = crate::comments::map_proposals_dir(store) else { return Vec::new() };
    let Ok(entries) = store.list_dir(&dir) else { return Vec::new() };
    let mut out: Vec<PlanProposalFact> = entries
        .into_iter()
        .filter(|e| e.name.ends_with(".json"))
        .filter_map(|e| store.read_text(dir.join(&e.name)).ok())
        .filter_map(|text| serde_json::from_str::<crate::map_plan::MapPlanProposal>(&text).ok())
        .filter(|p| p.rows.iter().any(|r| r.state == crate::map_plan::RowState::Waiting))
        .map(|p| PlanProposalFact { id: p.id, created_at: p.created_at })
        .collect();
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    out
}

/// DIB-FR-EIXK: the pending proposals to the HLD files, with the count of
/// hunks that wait for a decision. DIB-FR-FSBB: each names the
/// project-relative path of its HLD file, as the settings give it.
fn hld_hunks(root: &RootFs, paths: &[String]) -> Vec<HunkFact> {
    paths
        .iter()
        .filter_map(|path| crate::prompt_proposals::pending_for(root, path).map(|p| (path, p)))
        .map(|(path, p)| HunkFact {
            waiting: p.counts.pending + p.counts.discussing,
            proposal_id: p.id,
            path: path.clone(),
            created_at: p.created_at,
        })
        .collect()
}

/// DIB-FR-RPGJ: the inbox of the snapshot.
pub fn inbox_of<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> Vec<InboxItem> {
    let (index, _) = read_index(&snapshot.root, &snapshot.settings);
    let paths: Vec<String> =
        index.files.iter().filter(|f| !f.missing).map(|f| f.path.clone()).collect();
    let facts = crate::factory::orchestrator::facts::OrchestratorFacts::of(snapshot);
    let found = gaps(
        &index,
        &PlanView { document: &snapshot.plan.document, states: &snapshot.plan.states },
        &facts,
    );
    let gap = GapFact {
        unplanned: found.unplanned,
        changed: found.changed_since_planned.into_iter().map(|c| c.feature_id).collect(),
    };
    let proposals = app
        .open_project_state()
        .and_then(|p| p.require_store().ok())
        .map(|store| plan_proposals(&store))
        .unwrap_or_default();
    let now = crate::notes::now_rfc3339();
    derive(&InboxInputs {
        document: &snapshot.plan.document,
        items: &snapshot.view.items,
        store: &snapshot.store,
        runs: &snapshot.runs,
        pause: snapshot.store.pause.as_ref(),
        reached: &snapshot.reached,
        plan_proposals: &proposals,
        hunks: &hld_hunks(&snapshot.root, &paths),
        gaps: &gap,
        queue_proposals: &snapshot.store.queue_proposals,
        now: &now,
    })
}

/// DIB-FR-IJHY: the count of items of each kind.
fn counts(items: &[InboxItem]) -> BTreeMap<String, serde_json::Value> {
    let mut map: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for item in items {
        let entry = map.entry(item.kind.as_str().to_string()).or_insert(0.into());
        *entry = (entry.as_u64().unwrap_or(0) + 1).into();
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
    let items = inbox_of(app, &snapshot);
    let mut fields = counts(&items);
    fields.insert("items".into(), items.len().into());
    op.done(fields);
    Ok(items)
}

/// What one item says for DIB-FR-YWOK: its id, its items, its run, its
/// title, and its count. The instant of an item that waits since the call is
/// not part of it.
type Entry = (String, Vec<String>, Option<String>, String, usize);

fn signature(items: &[InboxItem]) -> Vec<Entry> {
    items
        .iter()
        .map(|i| {
            (i.id.clone(), i.item_ids.clone(), i.run_id.clone(), i.title.clone(), i.waiting_count)
        })
        .collect()
}

/// DIB-FR-YWOK: emit `"factory inbox changed"` where the list differs from
/// the list of the last emission of the project.
pub fn emit_if_changed<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) -> bool {
    type Last = Mutex<HashMap<String, Vec<Entry>>>;
    static LAST: OnceLock<Last> = OnceLock::new();
    let items = inbox_of(app, snapshot);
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
