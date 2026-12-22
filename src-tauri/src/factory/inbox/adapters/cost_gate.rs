//! DIB-FR-NVLC: the adapter `cost_gate`. Its source is the pause of the
//! Factory and the scopes whose limit is reached (per `SPL-spend-and-limits.md`).

use crate::factory::orchestrator::model::PauseReason;
use crate::factory::spend::model::SpendScope;

use super::{name_of, AdapterInputs, InboundItem};
use crate::factory::inbox::model::InboxKind;

/// One item while the Factory is paused with the reason `cost_gate`.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let base = inputs.base;
    let Some(pause) = base.pause.filter(|p| p.reason == PauseReason::CostGate) else {
        return Vec::new();
    };
    let names: Vec<String> = base
        .reached
        .iter()
        .map(|s| match s {
            SpendScope::Milestone { item_id } => name_of(base.document, item_id),
            SpendScope::Release { name } => name.clone(),
            SpendScope::Project => String::new(),
        })
        .collect();
    let mut entry = InboundItem::new(InboxKind::CostGate, None, names.join(", "), pause.at.clone());
    entry.item_ids = base
        .reached
        .iter()
        .filter_map(|s| match s {
            SpendScope::Milestone { item_id } => Some(item_id.clone()),
            _ => None,
        })
        .collect();
    vec![entry]
}
