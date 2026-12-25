//! The holds beside those of a start: a hold by the Maintainer (FOR-FR-QZJR,
//! FOR-FR-VTAO), and the release of a hold by the author (FOR-FR-SDCO).

use std::collections::HashSet;

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_HOLD_CYCLE, ERR_NOT_HELD, ERR_UNKNOWN_ITEM};
use crate::factory::FactoryError;
use crate::flow_validation::model::Hierarchy;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::model::{FactoryItemKind, FactoryState, HeldBy, Hold, ItemStatus};
use super::oplog::Op;
use super::ops_control::state_after;
use super::snapshot::Snapshot;
use super::store::{home, start_lock_for, update};

/// FOR-FR-QZJR: how many items one hold waits for at most.
pub const MAX_HOLD_ITEMS: usize = 10;

/// FOR-FR-QZJR: whether `from` waits or is held for `target`, directly or
/// through other items. A container stands for each item under it.
fn waits_for(snapshot: &Snapshot, from: &str, target: &str) -> bool {
    let hierarchy = Hierarchy::new(&snapshot.plan.document.items);
    let mut seen: HashSet<String> = HashSet::new();
    let mut open = vec![from.to_string()];
    while let Some(id) = open.pop() {
        if id == target {
            return true;
        }
        if !seen.insert(id.clone()) {
            continue;
        }
        open.extend(hierarchy.leaves_under(&id).into_iter().map(str::to_string));
        if let Some(item) = snapshot.view.item(&id) {
            open.extend(item.waits_on.iter().cloned());
        }
        if let Some(hold) = snapshot.store.hold(&id) {
            open.extend(hold.until.iter().cloned());
        }
    }
    false
}

/// FOR-FR-QZJR: why the hold is refused, or `Ok`.
fn check(snapshot: &Snapshot, item_id: &str, until: &[String]) -> Result<(), FactoryError> {
    let work = |id: &str| {
        snapshot.view.item(id).filter(|i| i.kind != FactoryItemKind::Feature).map(|i| i.status)
    };
    let status = work(item_id).ok_or_else(FactoryError::unknown_item)?;
    if !matches!(status, ItemStatus::Ready | ItemStatus::Waiting)
        || snapshot.view.holds_standing.contains(item_id)
    {
        let status = if status == ItemStatus::Waiting { ItemStatus::Held } else { status };
        return Err(FactoryError::passed_on(status.as_str()));
    }
    if until.is_empty() || until.len() > MAX_HOLD_ITEMS {
        return Err(FactoryError::new(
            ERR_UNKNOWN_ITEM,
            format!("A hold names 1 to {MAX_HOLD_ITEMS} tasks or defects to wait for."),
        ));
    }
    for id in until {
        let other = work(id).ok_or_else(FactoryError::unknown_item)?;
        if other.is_finished() || waits_for(snapshot, id, item_id) {
            return Err(FactoryError::new(
                ERR_HOLD_CYCLE,
                format!("The hold for {id} cannot end: it is finished, or it waits for the item."),
            ));
        }
    }
    Ok(())
}

/// FOR-FR-QZJR: in-process `hold_item_for(item_id, until)`. The start lock is
/// held, so the item does not start between the check and the write.
pub fn hold_item_for<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    until: &[String],
) -> Result<(), FactoryError> {
    let op = Op::start(app, buffer, "hold_item_for");
    let run = || {
        let home = home(app)?;
        let lock = start_lock_for(&home.project_key);
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let snapshot = Snapshot::take(app, effects)?;
        check(&snapshot, item_id, until)?;
        update(&home, |state| {
            state.holds.retain(|h| h.item_id != item_id);
            state.holds.push(Hold {
                item_id: item_id.to_string(),
                until: until.to_vec(),
                by: HeldBy::Maintainer,
            });
            Ok(())
        })
    };
    run().map_err(|e| op.refuse(e))?;
    super::recompute::schedule(app);
    op.done(crate::log_fields! { "item_id" => item_id, "until" => until.len() });
    Ok(())
}

/// FOR-FR-SDCO: `release_factory_hold(item_id)`. The author started an item
/// that the author holds, so its release is an accepted start.
pub fn release_hold_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "release_factory_hold");
    let run = || {
        let by = update(&home(app)?, |state| {
            let by = state.hold(item_id).map(|h| h.by).ok_or_else(|| {
                FactoryError::new(ERR_NOT_HELD, "The item has no hold to release.")
            })?;
            state.holds.retain(|h| h.item_id != item_id);
            if by == HeldBy::Author {
                state.accept_start(item_id);
            }
            Ok(by)
        })?;
        super::recompute::schedule(app);
        Ok((by, state_after(app, effects, true)?))
    };
    let (by, state) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "item_id" => item_id,
        "by" => match by { HeldBy::Author => "author", HeldBy::Maintainer => "maintainer" },
    });
    Ok(state)
}
