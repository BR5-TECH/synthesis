//! DIB-FR-HEOW: the adapter `focus_proposals`. Its source is the focus proposal
//! of an agent in the Factory state (FBR-FR-LIII).

use super::{accept, one_line, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef};

/// One item while a focus proposal waits.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let Some(proposal) = inputs.base.focus_proposal else { return Vec::new() };
    let mut entry = InboundItem::new(
        InboxKind::FocusProposal,
        Some(proposal.id.clone()),
        one_line(&proposal.text),
        proposal.at.clone(),
    );
    entry.asked_by = Some(proposal.agent_id.clone());
    entry.item_ids = proposal.item_ids.clone();
    entry.proposal_ref = Some(ProposalRef { kind: "focus", id: proposal.id.clone() });
    entry.recommendation = accept(
        "The focus changes what the brief shows first, and no order.",
        &format!("{}{:?}", proposal.text, proposal.item_ids),
    );
    vec![entry]
}
