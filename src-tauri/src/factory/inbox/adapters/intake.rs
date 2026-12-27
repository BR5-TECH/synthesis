//! DIB-FR-HYGC: the adapter `intake`. Its source is the requests from outside
//! whose question set waits for an answer.

use super::{AdapterInputs, InboundItem};
use crate::factory::inbox::model::{InboxKind, RequestEntry};

/// One item for each such request.
pub fn items(inputs: &AdapterInputs<'_>) -> Vec<InboundItem> {
    let item = |request: &crate::factory::intake::model::WaitingRequest| {
        let mut item = InboundItem::new(
            InboxKind::RequestQuestion,
            Some(request.id.clone()),
            request.title.clone(),
            request.asked_at.clone(),
        );
        item.from = Some(request.from.clone());
        item.request = Some(RequestEntry {
            id: request.id.clone(),
            discussion_id: request.discussion_id.clone(),
            questions: request.questions,
        });
        item
    };
    inputs.waiting_requests.iter().map(item).collect()
}
