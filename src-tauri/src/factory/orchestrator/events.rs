//! FOR-FR-MDXF: `"factory changed"`, emitted where a status, the
//! `delivered_outside` mark of an item, the unpublished change requests, or the
//! plan revision changed since the last emission of the project. FOR-FR-NUTN:
//! also where the set of old coverage results changed.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::project_scope::events::EmitToProject as _;

use super::model::ItemStatus;
use super::snapshot::Snapshot;
use super::store::UnpublishedChangeRequest;

/// FOR-FR-MDXF: `"factory changed"`, payload `{ revision }`.
pub const FACTORY_CHANGED: &str = "factory-changed";

#[derive(Clone, Serialize)]
struct ChangedPayload {
    revision: String,
}

/// What the last emission of a project said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Emitted {
    pub revision: String,
    pub statuses: Vec<(String, ItemStatus)>,
    /// FOR-FR-DQWM: the ids of the items delivered outside the Factory.
    pub delivered_outside: Vec<String>,
    /// FOR-FR-OBVS: a drop, an archive, or a restore changes this list alone.
    pub unpublished: Vec<UnpublishedChangeRequest>,
    /// TCV-FR-XPHA: the features whose coverage result is old.
    pub old_coverage: Vec<String>,
    pub paused: bool,
    /// FMR-FR-FWGM: the merge state of each item that awaits its merge.
    pub merges: Vec<(String, crate::factory::merge_rule::model::MergeState)>,
}

impl Emitted {
    pub fn of(snapshot: &Snapshot) -> Self {
        Emitted {
            revision: snapshot.plan.revision.clone(),
            statuses: snapshot.view.items.iter().map(|i| (i.item_id.clone(), i.status)).collect(),
            delivered_outside: snapshot
                .view
                .items
                .iter()
                .filter(|i| i.delivered_outside)
                .map(|i| i.item_id.clone())
                .collect(),
            unpublished: snapshot.unpublished(),
            old_coverage: crate::factory::coverage::old_results(snapshot),
            paused: snapshot.store.pause.is_some(),
            merges: snapshot
                .view
                .items
                .iter()
                .filter_map(|i| Some((i.item_id.clone(), i.merge.clone()?)))
                .collect(),
        }
    }
}

fn last() -> &'static Mutex<HashMap<String, Emitted>> {
    static LAST: OnceLock<Mutex<HashMap<String, Emitted>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(HashMap::new()))
}

/// FOR-FR-MDXF: emit `"factory changed"` where the statuses, the pause, or the
/// revision differ from the last emission of the project. `force` emits
/// also where they do not: an operation that changed the Factory state
/// emits, so each surface reads it again. Answers whether it emitted.
pub fn emit_if_changed<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot, force: bool) -> bool {
    let now = Emitted::of(snapshot);
    let changed = {
        let mut map = last().lock().unwrap_or_else(|p| p.into_inner());
        let key = snapshot.home.project_key.clone();
        let changed = map.get(&key) != Some(&now);
        map.insert(key, now.clone());
        changed
    };
    if changed || force {
        let _ = app.emit_project(FACTORY_CHANGED, ChangedPayload { revision: now.revision });
    }
    changed || force
}
