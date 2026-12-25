//! The operations on the whole Factory: `get_factory_state`, the autonomy
//! (FOR-FR-MSQP), the pause (FOR-FR-QJMR, FOR-FR-CEUR), and the queue
//! changes with their proposals (FOR-FR-DBTP, FOR-FR-TCQT, FOR-FR-STSU,
//! FOR-FR-JNZO).

use tauri::{AppHandle, Runtime};

use crate::factory::error::{ERR_NOT_APPROVABLE, ERR_UNKNOWN_PROPOSAL};
use crate::factory::FactoryError;
use crate::flow_validation::model::Kind;
use crate::logging::LogBuffer;
use crate::project_settings::factory_settings::{
    save_factory_settings_to, AutonomyLevel, FactorySaveError, ItemAutonomy,
};

use super::effects::FactoryEffects;
use super::events::emit_if_changed;
use super::model::{
    AutonomyScope, FactoryPause, FactoryState, PauseReason, ProposalDecision, QueueChange,
    QueuePreview, QueueProposal,
};
use super::oplog::Op;
use super::queue_change::{preview, write_change};
use super::snapshot::Snapshot;
use super::store::{home, update};

/// The state of a fresh snapshot, emitted where it changed.
fn state_after<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    force: bool,
) -> Result<FactoryState, FactoryError> {
    let snapshot = Snapshot::take(app, effects)?;
    emit_if_changed(app, &snapshot, force);
    Ok(snapshot.state(snapshot.roles(app)))
}

/// FOR contract surface: `get_factory_state()`.
pub fn get_state_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "get_factory_state");
    let snapshot = Snapshot::take(app, effects).map_err(|e| op.refuse(e))?;
    let state = snapshot.state(snapshot.roles(app));
    op.done(crate::log_fields! {
        "items" => state.items.len(),
        "proposals" => state.queue_proposals.len(),
        "paused" => state.paused.is_some(),
    });
    Ok(state)
}

/// FOR-FR-MSQP: `set_factory_autonomy(scope, level)`.
pub fn set_autonomy_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    scope: AutonomyScope,
    level: Option<AutonomyLevel>,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "set_factory_autonomy");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        let mut record = snapshot.settings.clone();
        match &scope {
            // A project level of null is the default level.
            AutonomyScope::Project => record.autonomy = level.unwrap_or_default(),
            AutonomyScope::Item { item_id } => {
                match snapshot.plan.item(item_id).map(|i| i.kind) {
                    None => return Err(FactoryError::unknown_item()),
                    Some(Kind::Epic) => {
                        return Err(FactoryError::new(
                            ERR_NOT_APPROVABLE,
                            "An epic has no autonomy level.",
                        ))
                    }
                    Some(_) => {}
                }
                record.item_autonomy.retain(|m| m.item_id != *item_id);
                if let Some(level) = level {
                    record.item_autonomy.push(ItemAutonomy { item_id: item_id.clone(), level });
                }
            }
        }
        save_factory_settings_to(&snapshot.root, &record).map_err(|e| match e {
            FactorySaveError::Invalid(r) => FactoryError::settings_invalid(r.key, r.message),
            FactorySaveError::Store(cause) => FactoryError::store(&cause),
        })?;
        super::recompute::schedule(app);
        state_after(app, effects, true)
    };
    let state = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "scope" => match scope { AutonomyScope::Project => "project", AutonomyScope::Item { .. } => "item" },
        "level" => level.map(AutonomyLevel::as_str).unwrap_or("none"),
    });
    Ok(state)
}

/// FOR-FR-QJMR: set the pause. A pause while paused keeps the first reason.
/// Answers whether the pause was set now.
pub fn set_pause<R: Runtime>(
    app: &AppHandle<R>,
    reason: PauseReason,
) -> Result<bool, FactoryError> {
    let home = home(app)?;
    update(&home, |state| {
        if state.pause.is_some() {
            return Ok(false);
        }
        state.pause = Some(FactoryPause { reason, at: crate::notes::now_rfc3339() });
        Ok(true)
    })
}

/// FOR-FR-QJMR: `pause_factory(reason)`. Runs in flight continue.
pub fn pause_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    reason: PauseReason,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "pause_factory");
    let run = || {
        let set = set_pause(app, reason)?;
        Ok((set, state_after(app, effects, true)?))
    };
    let (set, state) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "reason" => reason.as_str(), "set" => set });
    Ok(state)
}

/// FOR-FR-CEUR: `resume_factory()`. The orchestrator then starts what is due.
pub fn resume_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "resume_factory");
    let run = || {
        let home = home(app)?;
        let cleared = update(&home, |state| Ok(state.pause.take().map(|p| p.reason)))?;
        super::recompute::schedule(app);
        Ok((cleared, state_after(app, effects, true)?))
    };
    let (cleared, state) = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "cleared" => cleared.map(PauseReason::as_str).unwrap_or("none"),
    });
    Ok(state)
}

/// FOR-FR-DBTP: `preview_queue_change(change)`. It writes nothing.
pub fn preview_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    change: QueueChange,
) -> Result<QueuePreview, FactoryError> {
    let op = Op::start(app, buffer, "preview_queue_change");
    let run = || {
        let snapshot = Snapshot::take(app, effects)?;
        preview(&snapshot, &change)
    };
    let found = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "steps" => change.len(),
        "added_overlaps" => found.added_overlaps.len(),
        "removed_overlaps" => found.removed_overlaps.len(),
    });
    Ok(found)
}

/// FOR-FR-TCQT: write a change whose plan revision is current.
fn apply_checked<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    change: &QueueChange,
    plan_revision: &str,
) -> Result<(), FactoryError> {
    let snapshot = Snapshot::take(app, effects)?;
    snapshot.plan.require_revision(plan_revision)?;
    write_change(app, &snapshot.plan, change)
}

/// FOR-FR-TCQT: `apply_queue_change(change, plan_revision)`.
pub fn apply_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    change: QueueChange,
    plan_revision: &str,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "apply_queue_change");
    let run = || {
        apply_checked(app, effects, &change, plan_revision)?;
        super::recompute::schedule(app);
        state_after(app, effects, true)
    };
    let state = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "steps" => change.len() });
    Ok(state)
}

/// FOR-FR-STSU: in-process `record_queue_proposal(proposal)`. The Factory
/// state keeps the change, the agent, the comment that carries the reason,
/// and the plan revision. Answers the proposal id.
pub fn record_queue_proposal<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    change: QueueChange,
    agent_id: &str,
    comment_ref: &str,
    plan_revision: &str,
) -> Result<String, FactoryError> {
    let op = Op::start(app, buffer, "record_queue_proposal");
    let id = format!("qp{:x}", crate::stamp::unique_nanos());
    let proposal = QueueProposal {
        id: id.clone(),
        change,
        agent_id: agent_id.to_string(),
        comment_ref: comment_ref.to_string(),
        plan_revision: plan_revision.to_string(),
        at: crate::notes::now_rfc3339(),
    };
    let steps = proposal.change.len();
    let run = || {
        let home = home(app)?;
        update(&home, |state| {
            state.queue_proposals.push(proposal.clone());
            Ok(())
        })
    };
    run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! { "proposal_id" => &id, "steps" => steps });
    super::recompute::schedule(app);
    Ok(id)
}

/// FOR-FR-JNZO: `decide_queue_proposal(proposal_id, decision, plan_revision)`.
/// An accept applies the change as `apply_queue_change` does; a reject writes
/// nothing to the plan. Each decision removes the proposal.
pub fn decide_impl<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    effects: &dyn FactoryEffects<R>,
    proposal_id: &str,
    decision: ProposalDecision,
    plan_revision: &str,
) -> Result<FactoryState, FactoryError> {
    let op = Op::start(app, buffer, "decide_queue_proposal");
    let run = || {
        let home = home(app)?;
        let proposal = super::store::load(&home)?
            .queue_proposals
            .into_iter()
            .find(|p| p.id == proposal_id)
            .ok_or_else(|| {
                FactoryError::new(ERR_UNKNOWN_PROPOSAL, "No queue proposal has this id.")
            })?;
        // FOR-FR-UTFO: each decision names a revision, and a stale one writes
        // nothing.
        if decision == ProposalDecision::Reject {
            Snapshot::take(app, effects)?.plan.require_revision(plan_revision)?;
        }
        if decision == ProposalDecision::Accept {
            apply_checked(app, effects, &proposal.change, plan_revision)?;
        }
        update(&home, |state| {
            state.decide_proposal(&proposal, decision == ProposalDecision::Accept);
            Ok(())
        })?;
        super::recompute::schedule(app);
        state_after(app, effects, true)
    };
    let state = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "proposal_id" => proposal_id,
        "decision" => match decision { ProposalDecision::Accept => "accept", ProposalDecision::Reject => "reject" },
    });
    Ok(state)
}
