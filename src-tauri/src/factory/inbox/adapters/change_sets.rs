//! DIB-FR-VBRZ: the adapter `change_sets`. Its source is the unpublished change
//! requests of the features.

use super::{name_of, AdapterInputs, InboundItem};
use crate::factory::inbox::model::InboxKind;

/// One reminder for each feature with a change request that has no task yet, in
/// the order of the records.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let base = inputs.base;
    let mut out: Vec<InboundItem> = Vec::new();
    // A change request whose task exists waits for its approval, not for a task.
    for change in base.unpublished.iter().filter(|u| u.item_id.is_none()) {
        let feature = change.feature_id.as_str();
        if let Some(item) = out.iter_mut().find(|i| i.item_id.as_deref() == Some(feature)) {
            item.waiting_count += 1;
            continue;
        }
        let mut item = InboundItem::new(
            InboxKind::ChangeSet,
            Some(feature.to_string()),
            name_of(base.document, feature),
            base.now.to_string(),
        );
        item.item_id = Some(feature.to_string());
        item.waiting_count = 1;
        // FRG-FR-YHJH: the component filter reads the HLD features of the item.
        let cited = base.items.iter().find(|i| i.item_id == feature);
        item.feature_ids = cited.map(|i| i.hld.clone()).unwrap_or_default();
        out.push(item);
    }
    out
}
