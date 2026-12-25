//! DIB-FR-HEOW: the adapter `queue_proposals`. Its source is the queue
//! proposals of agents in the Factory state.

use super::{accept, name_of, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef};

/// One item for each queue proposal.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let base = inputs.base;
    base.queue_proposals
        .iter()
        .map(|q| {
            let mut ids: Vec<String> = Vec::new();
            for step in &q.change {
                for id in step.item_ids() {
                    if !ids.iter().any(|x| x == id) {
                        ids.push(id.to_string());
                    }
                }
            }
            // The title names the first item that the change moves.
            let title = ids.first().map(|id| name_of(base.document, id)).unwrap_or_default();
            let mut entry =
                InboundItem::new(InboxKind::QueueProposal, Some(q.id.clone()), title, q.at.clone());
            entry.asked_by = Some(q.agent_id.clone());
            entry.proposal_ref = Some(ProposalRef { kind: "queue", id: q.id.clone() });
            entry.item_ids = ids;
            entry.recommendation = accept("The agent gives its reason in its comment.");
            entry
        })
        .collect()
}
