//! DIB-FR-EEKX, DIB-FR-GBVX: `accept_inbox_recommendations`. Each item is decided
//! through the operation that owns it, so this module adds no rule of its own.
//! Only the author's surface calls it: no agent tool reaches it.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};

use crate::factory::brief::ops::decide_focus_impl;
use crate::factory::error::ERR_NOT_RECOMMENDED;
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::model::ProposalDecision;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::ops_control::{decide_impl, get_state_impl};
use crate::factory::FactoryError;
use crate::graduation::FollowUpDecision;
use crate::logging::{LogBuffer, LogSink};

use super::model::{InboxItem, InboxKind, Recommendation, RecommendedAnswer};
use super::ops::list_impl;

/// One recommendation, with the answer and the basis that the author saw.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Chosen {
    pub id: String,
    pub answer: RecommendedAnswer,
    pub basis: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceptResult {
    Applied,
    Refused,
}

/// DIB-FR-EEKX: the result of one item.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AcceptedItem {
    pub id: String,
    pub result: AcceptResult,
    pub error: Option<FactoryError>,
}

fn not_recommended() -> FactoryError {
    FactoryError::new(ERR_NOT_RECOMMENDED, "This item has no such recommendation any more.")
}

fn apply<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item: &InboxItem,
    answer: RecommendedAnswer,
) -> Result<(), FactoryError>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let reference = item.proposal_ref.as_ref().ok_or_else(not_recommended)?;
    let decision = match answer {
        RecommendedAnswer::Accept => ProposalDecision::Accept,
        RecommendedAnswer::Dismiss => ProposalDecision::Reject,
    };
    match item.kind {
        InboxKind::HldHunk if answer == RecommendedAnswer::Accept => {
            crate::prompt_proposals::accept_pending_in_process(
                app,
                &reference.id,
                crate::conversation::Place::inbox(&item.id),
            )
            .map_err(|e| FactoryError::passed_on(&e))
        }
        InboxKind::QueueProposal => {
            let revision = get_state_impl(app, buffer, effects)?.plan_revision;
            decide_impl(app, buffer, effects, &reference.id, decision, &revision).map(|_| ())
        }
        InboxKind::FocusProposal => {
            decide_focus_impl(app, buffer, effects, &reference.id, decision).map(|_| ())
        }
        // DIB-FR-ZAAZ: the author gives the Go for a follow-up on its page.
        InboxKind::FollowUp if answer == RecommendedAnswer::Dismiss => {
            let run_id = item.run_id.as_deref().ok_or_else(not_recommended)?;
            crate::graduation::decide_follow_up_in_process(
                app,
                run_id,
                &reference.id,
                FollowUpDecision::Dismiss,
                None,
            )
            .map(|_| ())
            .map_err(|e| FactoryError::passed_on(&e))
        }
        // DIB-FR-NPYY: the work of the proposal is over.
        InboxKind::Go if answer == RecommendedAnswer::Dismiss => {
            super::reject::reject_work(app, buffer, effects, item, None, &mut Default::default())
        }
        // DIB-FR-DWWK: each other kind needs a decision of its own.
        _ => Err(not_recommended()),
    }
}

/// DIB-FR-EEKX: `accept_inbox_recommendations(items)`.
pub fn accept_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    chosen: &[Chosen],
) -> Result<Vec<AcceptedItem>, FactoryError>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    let op = Op::start(app, buffer, "accept_inbox_recommendations");
    let mut out = Vec::with_capacity(chosen.len());
    for one in chosen {
        let same = |i: &InboxItem| {
            let seen = |r: &Recommendation| r.answer == one.answer && r.basis == one.basis;
            i.id == one.id && i.recommendation.as_ref().is_some_and(seen)
        };
        // Each decision can change the list, so it is read again. A list that
        // does not read now refuses this item, and not what is applied already.
        let done = list_impl(app, buffer, effects).and_then(|items| {
            let item = items.iter().find(|i| same(i)).ok_or_else(not_recommended)?;
            apply(app, buffer, effects, item, one.answer)
        });
        out.push(AcceptedItem {
            id: one.id.clone(),
            result: if done.is_ok() { AcceptResult::Applied } else { AcceptResult::Refused },
            error: done.err(),
        });
    }
    let refused = out.iter().filter(|o| o.result == AcceptResult::Refused).count();
    op.done(crate::log_fields! { "applied" => out.len() - refused, "refused" => refused });
    Ok(out)
}
