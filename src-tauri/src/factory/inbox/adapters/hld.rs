//! DIB-FR-EIXK, DIB-FR-FSBB: the adapter `hld`. Its source is the pending
//! proposals to the HLD files.

use super::{accept, reject, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef, Rejected};

/// An HLD hunk item for each proposal with hunks that wait.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let base = inputs.base;
    let mut out: Vec<InboundItem> = Vec::new();
    // DIB-FR-EIXK, DIB-FR-FSBB: the title is the project-relative path of the
    // HLD file.
    for h in base.hunks.iter().filter(|h| h.waiting > 0) {
        let mut entry = InboundItem::new(
            InboxKind::HldHunk,
            Some(h.proposal_id.clone()),
            h.path.clone(),
            h.created_at.clone(),
        );
        entry.proposal_ref = Some(ProposalRef::new("prompt", &h.proposal_id));
        // DIB-FR-MPTN: the author discusses a hunk, so no answer is recommended.
        entry.recommendation = if h.discussing == 0 { accept(&h.reason, &h.basis) } else { None };
        entry.reject = reject(Rejected::Proposal, &format!("{} {}", h.basis, h.discussing));
        out.push(entry);
    }
    out
}
