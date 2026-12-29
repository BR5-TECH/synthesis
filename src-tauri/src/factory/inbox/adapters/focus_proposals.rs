//! DIB-FR-HEOW: the adapter `focus_proposals`. Its source is the focus proposal
//! of an agent in the Factory state (FBR-FR-LIII).

use super::{accept, one_line, reject, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef, Rejected};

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
    entry.proposal_ref = Some(ProposalRef::new("focus", &proposal.id));
    let about = format!("{}{:?}", proposal.text, proposal.item_ids);
    entry.recommendation = accept("The goal changes what shows first, and no order.", &about);
    entry.reject = reject(Rejected::Proposal, &about);
    vec![entry]
}
