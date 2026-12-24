//! DIB-FR-EIXK, DIB-FR-VTNS, DIB-FR-FSBB: the adapter `hld`. Its source is
//! the pending proposals to the HLD files and the gap analysis of the HLD
//! index against the plan.

use super::{AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef};

/// An HLD hunk item for each proposal with hunks that wait, and one HLD gaps
/// reminder while a gap stands.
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
        out.push(entry);
    }
    // DIB-FR-VTNS: one reminder, while a gap stands.
    let gaps = base.gaps;
    if !gaps.unplanned.is_empty() || !gaps.changed.is_empty() {
        let mut title = format!(
            "{} unplanned, {} changed since planned",
            gaps.unplanned.len(),
            gaps.changed.len()
        );
        match gaps.off_hld_specifications {
            0 => {}
            1 => title.push_str(", 1 specification not in the HLD"),
            n => title.push_str(&format!(", {n} specifications not in the HLD")),
        }
        let mut entry = InboundItem::new(InboxKind::HldGaps, None, title, base.now.to_string());
        entry.feature_ids = gaps.unplanned.iter().chain(gaps.changed.iter()).cloned().collect();
        out.push(entry);
    }
    out
}
