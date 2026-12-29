//! DIB-FR-YYFM to DIB-FR-LQZG: `reject_inbox_item`. Each rejection goes through the
//! operation that owns the item, so this module adds no rule of its own. Only the
//! author's surface calls it: no agent tool reaches it (DIB-FR-GBVX).

use tauri::{AppHandle, Runtime};

use super::model::{InboxItem, InboxKind, Rejected};
use super::ops::list_impl;
use crate::conversation::decisions::counted;
use crate::conversation::{DecisionKind, DecisionSubject, Place, SubjectKind};
use crate::factory::decided::Author;
use crate::factory::error::{ERR_ITEM_CHANGED, ERR_ITEM_GONE};
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::model::ProposalDecision;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::ops_control::get_state_impl;
use crate::factory::orchestrator::ops_shelf::shelve_items_impl;
use crate::factory::FactoryError;
use crate::graduation::FollowUpDecision;
use crate::logging::{LogBuffer, LogSink};
use crate::tasks::{set_status_in_process, TaskStatus};

fn gone() -> FactoryError {
    FactoryError::new(ERR_ITEM_GONE, "This item does not wait for you any more.")
}

/// What a rejection of a go item did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::factory) struct Done {
    rows: Vec<String>,
    archived: usize,
    shelved: usize,
}

impl Done {
    /// All that the item names.
    pub(in crate::factory) fn all_of(item: &InboxItem) -> Self {
        match item.reject.as_ref().map(|r| &r.of) {
            Some(Rejected::Rows(keys)) => Done { rows: keys.clone(), ..Done::default() },
            Some(Rejected::Work { archive, shelve }) => {
                Done { archived: archive.len(), shelved: shelve.len(), ..Done::default() }
            }
            _ => Done::default(),
        }
    }
}

/// DIB-FR-TIMG, DIB-FR-AHJO, DIB-FR-VDFX: take away what a go item is about. A step
/// that fails stops the act, and `done` holds what was done before it. The shelf comes
/// first, because it is one write that checks each item.
pub(super) fn reject_work<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    item: &InboxItem,
    reason: Option<String>,
    done: &mut Done,
) -> Result<(), FactoryError> {
    match item.reject.as_ref().map(|r| &r.of) {
        Some(Rejected::Rows(keys)) => {
            let at = item.proposal_ref.as_ref().ok_or_else(gone)?;
            let discussion = at.discussion_id.as_deref().ok_or_else(gone)?;
            let (_, rejected) = crate::map_plan::reject_rows(app, discussion, &at.id, keys)
                .map_err(|e| FactoryError::new(&e.code, e.message))?;
            done.rows = rejected;
        }
        Some(Rejected::Work { archive, shelve }) => {
            if !shelve.is_empty() {
                shelve_items_impl(app, buffer, effects, shelve, reason)?;
                done.shelved = shelve.len();
            }
            for id in archive {
                set_status_in_process(app, id, TaskStatus::Archived)
                    .map_err(|e| FactoryError::passed_on(&e))?;
                done.archived += 1;
            }
        }
        _ => return Err(gone()),
    }
    Ok(())
}

impl<R: Runtime> Author<'_, R> {
    /// DIB-FR-LQZG, DIB-FR-VDFX: the one entry of an act on a go item, with what it did.
    /// An act that did nothing has none (CTL-FR-BIEO).
    pub(in crate::factory) fn record_work_rejected(
        &self,
        item: &InboxItem,
        done: &Done,
        place: Place,
    ) {
        if let Some(at) = item.proposal_ref.as_ref().filter(|_| !done.rows.is_empty()) {
            let store = crate::project::OpenProject::open_project_state(self.app)
                .and_then(|project| project.require_store().ok());
            let discussion = at.discussion_id.as_deref().unwrap_or_default();
            let proposal = store.and_then(|store| {
                let all = crate::map_plan::proposals_in(&store, discussion);
                all.into_iter().find(|p| p.id == at.id)
            });
            if let Some(proposal) = proposal {
                crate::map_plan::record_rows_rejected(self.app, &proposal, &done.rows, place);
            }
            return;
        }
        let mut parts = Vec::new();
        if done.archived > 0 {
            parts.push(format!("{} archived", counted(done.archived, "task")));
        }
        if done.shelved > 0 {
            parts.push(format!("{} put on the shelf", counted(done.shelved, "item")));
        }
        if parts.is_empty() {
            return;
        }
        let words = format!("You rejected work of {}: {}", item.title, parts.join(", "));
        let id = item.item_id.as_deref().unwrap_or_default();
        let subject = DecisionSubject::new(SubjectKind::Item, id, item.title.as_str());
        let here = Author { app: self.app, buffer: self.buffer, effects: self.effects, place };
        here.record_refused(DecisionKind::Go, subject, words);
    }
}

impl<R: Runtime> Author<'_, R>
where
    AppHandle<R>: LogSink + Clone + Send + 'static,
{
    /// DIB-FR-YYFM: `reject_inbox_item(id, basis, decided_at?)`.
    pub fn reject_inbox(&self, id: &str, basis: &str) -> Result<(), FactoryError> {
        let op = Op::start(self.app, self.buffer, "reject_inbox_item");
        let mut kind = "";
        let mut run = || {
            let items = list_impl(self.app, self.buffer, self.effects)?;
            let item = items.iter().find(|i| i.id == id).ok_or_else(gone)?;
            kind = item.kind.as_str();
            let seen = item.reject.as_ref().ok_or_else(gone)?;
            if seen.basis != basis {
                return Err(FactoryError::new(
                    ERR_ITEM_CHANGED,
                    "This item changed after you read it. Look at it again.",
                ));
            }
            self.reject(item)
        };
        run().map_err(|e| op.refuse(e))?;
        op.done(crate::log_fields! { "kind" => kind, "has_reason" => self.place.reason.is_some() });
        Ok(())
    }

    fn reject(&self, item: &InboxItem) -> Result<(), FactoryError> {
        let place = Place { inbox_id: Some(item.id.clone()), ..self.place.clone() };
        let (app, buffer, effects) = (self.app, self.buffer, self.effects);
        if item.kind == InboxKind::Go {
            let mut done = Done::default();
            let result = reject_work(app, buffer, effects, item, place.reason.clone(), &mut done);
            self.record_work_rejected(item, &done, place);
            return result;
        }
        let id = &item.proposal_ref.as_ref().ok_or_else(gone)?.id;
        let passed_on = |e: String| FactoryError::passed_on(&e);
        let here = Author { app, buffer, effects, place: place.clone() };
        match item.kind {
            InboxKind::HldHunk => {
                crate::prompt_proposals::decline_pending_in_process(app, id, place)
                    .map_err(passed_on)
            }
            InboxKind::QueueProposal => {
                let revision = get_state_impl(app, buffer, effects)?.plan_revision;
                here.decide_queue(id, ProposalDecision::Reject, &revision).map(|_| ())
            }
            InboxKind::FocusProposal => here.decide_focus(id, ProposalDecision::Reject).map(|_| ()),
            InboxKind::FollowUp => {
                let run_id = item.run_id.as_deref().ok_or_else(gone)?;
                let decision = FollowUpDecision::Dismiss;
                crate::graduation::decide_follow_up_in_process(app, run_id, id, decision, None)
                    .map_err(passed_on)?;
                crate::graduation::record_follow_up_decision(app, (run_id, id), decision, place);
                Ok(())
            }
            _ => Err(gone()),
        }
    }
}
