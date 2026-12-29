//! DIB-FR-HEOW: the adapter `queue_proposals`. Its source is the queue
//! proposals of agents in the Factory state.

use super::{accept, name_of, reject, AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, ProposalRef, Rejected};
use crate::factory::orchestrator::model::QueueStep;
use crate::flow_validation::model::FlowDocument;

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
            entry.proposal_ref = Some(ProposalRef::new("queue", &q.id));
            entry.item_ids = ids;
            entry.recommendation =
                accept(&change_words(base.document, &q.change), &format!("{:?}", q.change));
            entry.reject = reject(Rejected::Proposal, &format!("{:?}", q.change));
            entry
        })
        .collect()
}

/// DIB-FR-MPTN: what the change does, in words. The reason of the agent stands
/// in its comment, and the author must know what an accept changes.
fn change_words(document: &FlowDocument, change: &[QueueStep]) -> String {
    let name = |id: &str| match name_of(document, id) {
        name if name.is_empty() => id.to_string(),
        name => name,
    };
    let words = change.iter().map(|step| match step {
        QueueStep::AddEdge { from, to } => format!("{} waits for {}", name(to), name(from)),
        QueueStep::RemoveEdge { from, to } => {
            format!("{} no longer waits for {}", name(to), name(from))
        }
        QueueStep::AddExternalBlocker { item_id, url } => {
            format!("{} waits for {url}", name(item_id))
        }
        QueueStep::RemoveExternalBlocker { item_id, url } => {
            format!("{} no longer waits for {url}", name(item_id))
        }
        QueueStep::SetPriority { item_id, priority } => {
            format!("{} gets the priority {}", name(item_id), priority.as_str())
        }
        QueueStep::SetRelease { item_id, release: Some(release) } => {
            format!("{} goes to the release {release}", name(item_id))
        }
        QueueStep::SetRelease { item_id, release: None } => {
            format!("{} leaves its release", name(item_id))
        }
        QueueStep::Move { item_id, container_id } => {
            format!("{} moves to {}", name(item_id), name(container_id))
        }
    });
    let mut words: Vec<String> = words.collect();
    let more = words.len().saturating_sub(2);
    words.truncate(2);
    let line = words.join(", ");
    if more == 0 {
        format!("{line}.")
    } else {
        format!("{line}, and {more} more.")
    }
}
