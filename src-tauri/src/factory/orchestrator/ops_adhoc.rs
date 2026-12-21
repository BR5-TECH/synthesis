//! FOR-FR-DQKL, FOR-FR-YOFQ, FOR-FR-XWNB: `add_factory_adhoc_item`. An ad-hoc
//! item is a Factory item with no plan item. Only the author's surface calls
//! this operation: no agent tool, no queue proposal, and no plan proposal
//! reaches it.

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_BLANK_NAME, ERR_DRAFT_ALREADY_ADHOC, ERR_INVALID_CHANGE_NAME};
use crate::factory::hld::ChangeRequestRef;
use crate::factory::FactoryError;
use crate::logging::LogBuffer;

use super::effects::FactoryEffects;
use super::fingerprint::adhoc_fingerprint;
use super::model::FactoryItem;
use super::oplog::Op;
use super::ops_items::{after_change, require_known};
use super::snapshot::Snapshot;
use super::store::{update, AdhocRecord, Approval};

/// FOR-FR-YOFQ: the change name of the item, trimmed. A blank name is no
/// name. A name that is not a valid change name is refused.
fn change_name(openspec_change: Option<&str>) -> Result<Option<String>, FactoryError> {
    let Some(name) = openspec_change.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if !crate::openspec::change::valid_change_name(name) {
        return Err(FactoryError::new(
            ERR_INVALID_CHANGE_NAME,
            "The OpenSpec change name is not valid.",
        ));
    }
    Ok(Some(name.to_string()))
}

fn already_adhoc() -> FactoryError {
    FactoryError::new(ERR_DRAFT_ALREADY_ADHOC, "This draft is already an ad-hoc item.")
}

/// FOR-FR-DQKL: `add_factory_adhoc_item(draft_id, name, openspec_change?)`.
/// It creates the item and records its approval in the same write. A refused
/// call writes nothing (FOR-FR-YOFQ).
pub fn add_adhoc_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    draft_id: &str,
    name: &str,
    openspec_change: Option<String>,
) -> Result<FactoryItem, FactoryError> {
    let op = Op::start(app, buffer, "add_factory_adhoc_item");
    let has_change = openspec_change.is_some();
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        // FOR-FR-YOFQ: the draft, the name, and the change name.
        require_known(&snapshot, &ChangeRequestRef::Draft { draft_id: draft_id.to_string() })?;
        let name = name.trim();
        if name.is_empty() {
            return Err(FactoryError::new(ERR_BLANK_NAME, "The name is blank."));
        }
        let openspec_change = change_name(openspec_change.as_deref())?;
        if snapshot.store.adhoc.iter().any(|a| a.draft_id == draft_id) {
            return Err(already_adhoc());
        }
        // GSU-FR-IJEE: a draft that a graduation run holds is refused.
        crate::graduation::require_unlocked_draft(app, draft_id)
            .map_err(|reason| FactoryError::passed_on(&reason))?;
        let at = crate::notes::now_rfc3339();
        let mut record = AdhocRecord {
            id: String::new(),
            name: name.to_string(),
            draft_id: draft_id.to_string(),
            openspec_change,
            created_at: at.clone(),
        };
        // FOR-FR-PGML: the fingerprint of the approval.
        let fingerprint = adhoc_fingerprint(&snapshot.root, &record);
        let id = update(&snapshot.home, |state| {
            // The state is read again under its lock, so two calls for one
            // draft make one item.
            if state.adhoc.iter().any(|a| a.draft_id == draft_id) {
                return Err(already_adhoc());
            }
            record.id = state.next_adhoc_id();
            state.adhoc.push(record.clone());
            state.approvals.retain(|a| a.item_id != record.id);
            state.approvals.push(Approval {
                item_id: record.id.clone(),
                fingerprint,
                hld_hashes: Default::default(),
                at,
            });
            Ok(record.id.clone())
        })?;
        after_change(app, snapshot, &id)
    };
    let item = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "item_id" => &item.item_id,
        "has_openspec_change" => has_change,
    });
    Ok(item)
}
