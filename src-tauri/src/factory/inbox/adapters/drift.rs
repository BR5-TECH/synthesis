//! DIB-FR-UZID: the adapter `drift`. Its source is the drift checks that hold a
//! difference or work that waits for the author.

use super::{AdapterInputs, InboundItem, ProposalRef};
use crate::factory::inbox::model::InboxKind;

pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let item = |waiting: &crate::factory::inbox::model::WaitingDrift| {
        let (id, title) = (waiting.check_id.clone(), waiting.title.clone());
        let since = waiting.since.clone();
        let mut item = InboundItem::new(InboxKind::Drift, Some(id), title, since);
        item.proposal_ref = Some(ProposalRef::new("drift", &waiting.check_id));
        item.drift = Some(waiting.entry);
        item
    };
    inputs.drift.iter().map(item).collect()
}
