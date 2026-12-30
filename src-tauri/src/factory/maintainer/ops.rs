//! The actions of the Maintainer: MNT-FR-CKVS to MNT-FR-QYJC. The limits stand
//! here and not in the prompt.

use tauri::{AppHandle, Runtime};

use crate::comments::Participant;
use crate::factory::error::ERR_UNKNOWN_ITEM;
use crate::factory::orchestrator::effects::FactoryEffects;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::ops_holds::hold_item_for;
use crate::factory::orchestrator::store::{home, load as load_factory, lock_for, FactoryHome};
use crate::factory::FactoryError;
use crate::implementation_agents::SteeringMode;
use crate::logging::{LogBuffer, BUFFER};

use super::model::{ActionCause, ActionKind, ActionOutcome, MaintainerAction, MAX_ACTION_TEXT};
use super::{emit_changed, load, update};

/// MNT-FR-YJOJ.
pub const ERR_ACTION_NOT_ALLOWED: &str = "action_not_allowed";
/// MNT-FR-NAIU.
pub const ERR_BUDGET_SPENT: &str = "budget_spent";
/// MNT-FR-ZDRT.
pub const ERR_UNKNOWN_RUN: &str = "unknown_run";
pub const ERR_BLANK_REASON: &str = "blank_reason";
pub const ERR_TEXT_TOO_LONG: &str = "text_too_long";

/// MNT-FR-CKVS, MNT-FR-YJOJ: the cause of the turn that the comment
/// `comment_id` of `author` started, or `None` where it can cause no action.
pub fn cause_of<R: Runtime>(
    app: &AppHandle<R>,
    comment_id: &str,
    author: &Participant,
) -> Option<ActionCause> {
    if matches!(author, Participant::Human { .. }) {
        return Some(ActionCause::Author);
    }
    // DRF-FR-SZBL: the author asked for the next part of a check on its page.
    if crate::factory::drift::report::is_start(app, comment_id) {
        return Some(ActionCause::Author);
    }
    // MNT-FR-RXLH: the comment of the application that starts an event turn. No
    // comment of an agent has its id.
    let file = home(app).and_then(|home| load(&home)).ok()?;
    file.turn.filter(|turn| turn.comment_id == comment_id).map(|_| ActionCause::Event)
}

/// An action that was carried out, with what is left of the budget of its run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub action: MaintainerAction,
    /// `None` where no budget applies.
    pub actions_left: Option<usize>,
}

fn refused(code: &str, message: impl Into<String>) -> FactoryError {
    FactoryError::new(code, message)
}

/// The trimmed text, or its refusal.
fn checked(text: &str) -> Result<&str, FactoryError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(refused(ERR_BLANK_REASON, "The text is blank."));
    }
    if text.chars().count() > MAX_ACTION_TEXT {
        let message = format!("The text has more than {MAX_ACTION_TEXT} characters.");
        return Err(refused(ERR_TEXT_TOO_LONG, message));
    }
    Ok(text)
}

fn required(cause: Option<ActionCause>) -> Result<ActionCause, FactoryError> {
    cause.ok_or_else(|| {
        refused(
            ERR_ACTION_NOT_ALLOWED,
            "Only a message of the author or an event of the application allows this action.",
        )
    })
}

/// Keep the action in the record, and tell the surfaces.
fn record<R: Runtime>(
    app: &AppHandle<R>,
    home: &FactoryHome,
    mut action: MaintainerAction,
) -> Result<Done, FactoryError> {
    let done = update(home, |file| {
        if action.cause == ActionCause::Event {
            action.signals = file.turn.as_ref().map(|t| t.signals.clone()).unwrap_or_default();
        }
        file.record(action.clone());
        let left = action.run_id.as_deref().filter(|_| action.cause.is_limited());
        Ok(Done { actions_left: left.map(|id| file.budget_left(id)), action })
    })?;
    emit_changed(app);
    Ok(done)
}

fn action(kind: ActionKind, cause: ActionCause, reason: &str) -> MaintainerAction {
    MaintainerAction {
        id: format!("ma{:x}", crate::stamp::unique_nanos()),
        at: crate::notes::now_rfc3339(),
        kind,
        run_id: None,
        item_id: None,
        cause,
        signals: Vec::new(),
        reason: reason.to_string(),
        until: Vec::new(),
        outcome: ActionOutcome::Done,
        result: None,
    }
}

/// MNT-FR-NAIU, MNT-FR-ZDRT: carry out one action on a run. The action lock is
/// held over the check of the budget, the act, and the record, so two calls
/// never take the same place of the budget.
fn act_on_run<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    run_id: &str,
    text: &str,
    act: (ActionKind, Option<ActionCause>),
    carry_out: impl FnOnce(&str) -> Result<ActionOutcome, String>,
) -> Result<Done, FactoryError> {
    let (kind, cause) = act;
    let op = Op::start(app, buffer, "maintainer_action");
    let run = || {
        let home = home(app)?;
        let cause = required(cause)?;
        let text = checked(text)?;
        let lock = lock_for(&format!("maintainer-act:{}", home.project_key));
        let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
        let item = load_factory(&home)?.item_of_run(run_id).map(str::to_string);
        let item_id =
            item.ok_or_else(|| refused(ERR_UNKNOWN_RUN, "No run of a Factory item has this id."))?;
        if cause.is_limited() && load(&home)?.budget_left(run_id) == 0 {
            return Err(refused(ERR_BUDGET_SPENT, "The budget of this run is spent."));
        }
        let outcome = carry_out(text).map_err(|e| FactoryError::passed_on(&e))?;
        let done = MaintainerAction {
            run_id: Some(run_id.to_string()),
            item_id: Some(item_id),
            outcome,
            ..action(kind, cause, text)
        };
        record(app, &home, done)
    };
    let done = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "kind" => kind.as_str(), "run_id" => run_id, "cause" => done.action.cause.as_str()
    });
    Ok(done)
}

/// MNT-FR-BBBF: `message_factory_run(run_id, text, mode, cause)`.
pub fn message_factory_run<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    text: &str,
    mode: SteeringMode,
    cause: Option<ActionCause>,
) -> Result<Done, FactoryError> {
    act_on_run(app, &BUFFER, run_id, text, (ActionKind::Message, cause), |text| {
        crate::graduation::steer_from_maintainer(app, run_id, text, mode)
            .map(|_| ActionOutcome::Done)
    })
}

/// MNT-FR-CBNC: `restart_factory_run_turn(run_id, text, cause)`.
pub fn restart_factory_run_turn<R: Runtime>(
    app: &AppHandle<R>,
    run_id: &str,
    text: &str,
    cause: Option<ActionCause>,
) -> Result<Done, FactoryError> {
    act_on_run(app, &BUFFER, run_id, text, (ActionKind::Restart, cause), |text| {
        // MNT-FR-QYJC: the stop of the turn was carried out, so it is an action
        // also where the run could not go on.
        crate::graduation::restart_live_turn(app, run_id, text).map(|goes_on| match goes_on {
            true => ActionOutcome::Done,
            false => ActionOutcome::StoppedOnly,
        })
    })
}

/// MNT-FR-QFKW: `hold_factory_item(item_id, until, cause)`.
pub fn hold_factory_item<R: Runtime>(
    app: &AppHandle<R>,
    effects: &dyn FactoryEffects<R>,
    item_id: &str,
    until: &[String],
    reason: &str,
    cause: Option<ActionCause>,
) -> Result<Done, FactoryError> {
    let op = Op::start(app, &BUFFER, "maintainer_action");
    let run = || {
        let home = home(app)?;
        let cause = required(cause)?;
        let reason = checked(reason)?;
        if item_id.trim().is_empty() {
            return Err(refused(ERR_UNKNOWN_ITEM, "The call names no item."));
        }
        hold_item_for(app, &BUFFER, effects, item_id, until)?;
        let held = MaintainerAction {
            item_id: Some(item_id.to_string()),
            until: until.to_vec(),
            ..action(ActionKind::Hold, cause, reason)
        };
        record(app, &home, held)
    };
    let done = run().map_err(|e| op.refuse(e))?;
    op.done(crate::log_fields! {
        "kind" => "hold", "item_id" => item_id, "cause" => done.action.cause.as_str()
    });
    Ok(done)
}

/// FTL-FR-SZNE: in-process `record_maintainer_pause(cause, reason)`. A pause is
/// allowed for each turn, so a pause with no cause is not of the Maintainer.
pub fn record_maintainer_pause<R: Runtime>(
    app: &AppHandle<R>,
    cause: Option<ActionCause>,
    reason: &str,
) {
    let Some(cause) = cause else { return };
    let op = Op::start(app, &BUFFER, "maintainer_action");
    let kept =
        home(app).and_then(|home| record(app, &home, action(ActionKind::Pause, cause, reason)));
    match kept {
        Ok(_) => op.done(crate::log_fields! { "kind" => "pause", "cause" => cause.as_str() }),
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
}

/// MNT-FR-HXMV: `list_maintainer_actions(run_id?, since?)`, newest first.
pub fn list_actions<R: Runtime>(
    app: &AppHandle<R>,
    run_id: Option<&str>,
    since: Option<&str>,
) -> Result<Vec<MaintainerAction>, FactoryError> {
    let file = load(&home(app)?)?;
    let mut found: Vec<MaintainerAction> = file
        .actions
        .into_iter()
        .filter(|a| run_id.is_none_or(|id| a.run_id.as_deref() == Some(id)))
        .filter(|a| since.is_none_or(|at| a.at.as_str() > at))
        .collect();
    found.reverse();
    Ok(found)
}
