//! FOR-FR-YVJQ: `set_factory_shelf(target, entry)`. The shelf changes no
//! approval, stops no run, and writes nothing to the tracker.

use serde::Deserialize;
use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_DATE_INVALID, ERR_NOTE_TOO_LONG};
use crate::factory::hld::index::read_index;
use crate::factory::settings::change_record;
use crate::factory::FactoryError;
use crate::logging::LogBuffer;
use crate::project_settings::factory_settings::{
    date_ok, ShelfEntry, ShelfTarget, MAX_SHELF_NOTE_CHARS,
};

use super::effects::FactoryEffects;
use super::model::FactoryState;
use super::oplog::Op;
use super::ops_control::state_after;
use super::snapshot::Snapshot;

/// What the author says about an entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ShelfNote {
    #[serde(default)]
    pub note: Option<String>,
    /// FOR-FR-RFUY: `YYYY-MM-DD`, a reminder of the brief.
    #[serde(default)]
    pub until: Option<String>,
}

fn filled(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn entry_of(target: &ShelfTarget, given: ShelfNote) -> Result<ShelfEntry, FactoryError> {
    let (note, until) = (filled(given.note), filled(given.until));
    if note.as_ref().is_some_and(|n| n.chars().count() > MAX_SHELF_NOTE_CHARS) {
        return Err(FactoryError::new(
            ERR_NOTE_TOO_LONG,
            format!("The note has more than {MAX_SHELF_NOTE_CHARS} characters."),
        ));
    }
    if until.as_ref().is_some_and(|d| !date_ok(d)) {
        return Err(FactoryError::new(ERR_DATE_INVALID, "The date is not valid."));
    }
    Ok(ShelfEntry { target: target.clone(), note, until, at: crate::notes::now_rfc3339() })
}

/// FOR-FR-YVJQ: an id that names nothing is refused.
fn require_target(snapshot: &Snapshot, target: &ShelfTarget) -> Result<(), FactoryError> {
    let known = match target {
        // An ad-hoc item is no plan item.
        ShelfTarget::Item { item_id } => snapshot.plan.item(item_id).is_some(),
        ShelfTarget::HldFeature { feature_id } => {
            read_index(&snapshot.root, &snapshot.settings).0.resolve(feature_id).is_some()
        }
    };
    known.then_some(()).ok_or_else(FactoryError::unknown_item)
}

/// DIB-FR-AHJO: put plan items on the shelf, in one write and with one note.
pub fn shelve_items_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_ids: &[String],
    note: Option<String>,
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "shelve_factory_items");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let note = note.map(|text| crate::comments::one_line(&text, MAX_SHELF_NOTE_CHARS));
        let entry = |id: &String| {
            let target = ShelfTarget::Item { item_id: id.clone() };
            require_target(&snapshot, &target)?;
            entry_of(&target, ShelfNote { note: note.clone(), until: None })
        };
        let added = item_ids.iter().map(entry).collect::<Result<Vec<_>, _>>()?;
        change_record(&snapshot.root, |record| {
            record.shelf.retain(|e| !added.iter().any(|a| a.target == e.target));
            record.shelf.extend(added);
            Ok(())
        })?;
        super::recompute::schedule(app);
        Ok(())
    };
    run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "items" => item_ids.len() });
    Ok(())
}

pub fn set_shelf_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    target: ShelfTarget,
    entry: Option<ShelfNote>,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "set_factory_shelf");
    let on = entry.is_some();
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        // An entry of an item that is gone can still be taken off.
        let added = match entry {
            Some(given) => {
                require_target(&snapshot, &target)?;
                Some(entry_of(&target, given)?)
            }
            None => None,
        };
        change_record(&snapshot.root, |record| {
            record.shelf.retain(|e| e.target != target);
            record.shelf.extend(added);
            Ok(())
        })?;
        super::recompute::schedule(app);
        state_after(app, effects, true)
    };
    let state = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "target" => match target {
            ShelfTarget::Item { .. } => "item",
            ShelfTarget::HldFeature { .. } => "hld_feature",
        },
        "on" => on,
        "entries" => state.shelf.len(),
    });
    Ok(state)
}
