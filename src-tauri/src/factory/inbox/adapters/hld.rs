//! DIB-FR-EIXK, DIB-FR-FSBB: the adapter `hld`. Its source is the pending
//! proposals to the HLD files.

use super::{accept, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef};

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
        entry.proposal_ref = Some(ProposalRef { kind: "prompt", id: h.proposal_id.clone() });
        // DIB-FR-MPTN: the author discusses a hunk, so no answer is recommended.
        entry.recommendation = if h.discussing == 0 { accept(&h.reason, &h.basis) } else { None };
        out.push(entry);
    }
    out
}
