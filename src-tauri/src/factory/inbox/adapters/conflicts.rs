//! DIB-FR-QWEN: the adapter `conflicts`. Its source is the list of the things that two
//! people changed on the `synthesis` branch. One item stands for all of them.

use super::{AdapterInputs, InboundItem};
use crate::factory::inbox::model::InboxKind;

pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let Some(waiting) = inputs.conflicts else { return Vec::new() };
    let title = waiting.names.join(", ");
    let mut item = InboundItem::new(InboxKind::Conflict, None, title, waiting.since.clone());
    item.waiting_count = waiting.entry.open;
    item.conflict = Some(waiting.entry.clone());
    vec![item]
}
