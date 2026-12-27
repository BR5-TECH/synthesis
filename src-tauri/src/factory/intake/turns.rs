//! FIN-FR-LYWI to FIN-FR-BFRX: the turns that the inputs of the requests start,
//! one at a time in a project.

use tauri::{AppHandle, Runtime};

use super::model::{Input, StoredRequest, FAIL_TURN_LOST};
use super::{emit_changed, load_open, lock, request_of, target_of, update};
use crate::agent_conversations::{AgentTurn, AgentTurnState};
use crate::comments::{self, Discussion};
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::store::{home, FactoryHome};
use crate::fs::RootFs;
use crate::logging::BUFFER;
use crate::project::OpenProject as _;

/// How many losses of its turn end an input (FIN-FR-DIMN).
const MAX_LOSSES: u32 = 2;

/// What starts and sees the turns. A test gives its own.
pub trait Turns<R: Runtime> {
    /// Whether a turn runs in the thread.
    fn runs_in(&self, app: &AppHandle<R>, discussion_id: &str) -> bool;
    /// `None` while the turn runs. Then the cause, where it gave no answer.
    fn ended(&self, app: &AppHandle<R>, turn_id: &str) -> Option<Option<String>>;
    /// Start the turn of the slot agent for one comment. Answers the turn id.
    fn start(
        &self,
        app: &AppHandle<R>,
        thread: &Discussion,
        comment_id: &str,
    ) -> Result<String, String>;
}

pub struct LiveTurns;

impl<R: Runtime> Turns<R> for LiveTurns {
    fn runs_in(&self, app: &AppHandle<R>, discussion_id: &str) -> bool {
        crate::agent_conversations::turn_runs_in(app, discussion_id)
    }

    fn ended(&self, app: &AppHandle<R>, turn_id: &str) -> Option<Option<String>> {
        match crate::agent_conversations::turn_of(app, turn_id) {
            Some(turn) if turn.state == AgentTurnState::Running => None,
            Some(turn) => Some(ended_of(&turn).failure),
            None => Some(None),
        }
    }

    fn start(
        &self,
        app: &AppHandle<R>,
        thread: &Discussion,
        comment_id: &str,
    ) -> Result<String, String> {
        crate::factory::discussions::routing::dispatch_slot_turn(app, thread, comment_id)
    }
}

/// The store of the threads of the open project.
pub(super) fn store_of<R: Runtime>(app: &AppHandle<R>) -> Option<RootFs> {
    app.open_project_state()?.require_store().ok()
}

/// The thread of a request.
pub(super) fn thread_of(store: &RootFs, request: &StoredRequest) -> Option<Discussion> {
    comments::locate_discussion_of(store, &target_of(&request.id), &request.discussion_id)
}

/// FIN-FR-QNVK: the oldest input that can start now, with its request.
fn next<R: Runtime>(
    app: &AppHandle<R>,
    turns: &dyn Turns<R>,
    requests: &[StoredRequest],
) -> Option<(String, String)> {
    let waiting = |r: &StoredRequest| r.inputs.iter().any(|i| i.started);
    if requests.iter().any(waiting) {
        return None;
    }
    let mut open: Vec<(&Input, &StoredRequest)> =
        requests.iter().filter_map(|r| Some((r.inputs.first()?, r))).collect();
    open.sort_by(|a, b| a.0.at.cmp(&b.0.at));
    let free = open.into_iter().find(|(_, r)| !turns.runs_in(app, &r.discussion_id));
    free.map(|(input, r)| (r.id.clone(), input.comment_id.clone()))
}

/// FIN-FR-LYWI, FIN-FR-QNVK: start the turn of the next input, where none runs.
/// An input whose turn does not start makes its request `failed`, and the next
/// one follows.
pub fn start_next<R: Runtime>(app: &AppHandle<R>, turns: &dyn Turns<R>) {
    let Ok((home, file)) = load_open(app) else { return };
    if file.requests.iter().all(|r| r.inputs.is_empty()) {
        return;
    }
    let turn = lock(&home, "turns");
    let _held = turn.lock().unwrap_or_else(|p| p.into_inner());
    loop {
        // PMV-FR-VPTL.
        if crate::project_move::moves_now(app) {
            return;
        }
        let Ok(file) = super::load(&home) else { return };
        let Some((request_id, comment_id)) = next(app, turns, &file.requests) else { return };
        let op = Op::start(app, &BUFFER, "start_intake_turn");
        let thread = file
            .get(&request_id)
            .and_then(|request| thread_of(&store_of(app)?, request))
            .filter(|thread| !thread.resolved);
        // The mark comes first, so that a turn that ends at once finds it.
        if mark(&home, &request_id, &comment_id, |input| input.started = true).is_err() {
            return;
        }
        let started = match &thread {
            Some(thread) => turns.start(app, thread, &comment_id),
            None => Err(comments::ERR_DISCUSSION_NOT_FOUND.to_string()),
        };
        match started {
            Ok(turn_id) => {
                let named = mark(&home, &request_id, &comment_id, |input| {
                    input.turn_id = Some(turn_id.clone());
                });
                // A turn that took the comment as a message can be over before
                // its id is stored. Its end did not find the input then. The
                // cause goes with it, or a turn that fails at once reads as an
                // answer.
                if let Some(cause) = turns.ended(app, &turn_id).filter(|_| named.is_ok()) {
                    let ours = |i: &Input| i.turn_id.as_ref() == Some(&turn_id);
                    let _ = end(&home, &request_id, cause, ours);
                }
                op.done(crate::log_fields! { "request" => &request_id, "turn" => &turn_id });
                emit_changed(app, &request_id);
                return;
            }
            Err(cause) => {
                // FIN-FR-WHXM: a refusal that is no code is free text.
                let code = crate::factory::FactoryError::passed_on(&cause).code;
                op.note(
                    "intake turn not started",
                    crate::log_fields! { "request" => &request_id, "code" => &code },
                );
                if end(&home, &request_id, Some(code), |i| i.comment_id == comment_id).is_err() {
                    return;
                }
                emit_changed(app, &request_id);
            }
        }
    }
}

fn mark(
    home: &FactoryHome,
    request_id: &str,
    comment_id: &str,
    change: impl FnOnce(&mut Input),
) -> Result<(), crate::factory::FactoryError> {
    update(home, |file| {
        let request = file.get_mut(request_id);
        let input = request.and_then(|r| r.inputs.iter_mut().find(|i| i.comment_id == comment_id));
        if let Some(input) = input {
            change(input);
        }
        Ok(())
    })
}

/// FIN-FR-DIMN, FIN-FR-BFRX: a turn in the thread ended, or did not start.
/// `answers` names the inputs that it answers. The turn of another agent, which
/// the author called in the thread, answers none.
fn end(
    home: &FactoryHome,
    request_id: &str,
    failure: Option<String>,
    answers: impl Fn(&Input) -> bool,
) -> Result<(), crate::factory::FactoryError> {
    update(home, |file| {
        let Some(request) = file.get_mut(request_id) else { return Ok(()) };
        let before = request.inputs.len();
        request.inputs.retain(|i| !(i.started && answers(i)));
        // A failure in a turn of the author shows in the thread alone, unless
        // it is one more try of an input that failed.
        let counts = request.inputs.len() != before || request.failure.is_some();
        request.failure = failure.filter(|_| counts);
        Ok(())
    })
}

/// The turn that ended, as the intake reads it.
pub(super) struct Ended<'a> {
    pub turn_id: &'a str,
    pub comment_id: Option<&'a str>,
    pub outcome: &'static str,
    /// The cause, where it gave no answer.
    pub failure: Option<String>,
}

/// FIN-FR-BFRX: a turn that failed or that was cancelled has a cause.
pub(super) fn ended_of(turn: &AgentTurn) -> Ended<'_> {
    let outcome = turn.state.as_str();
    let failure = match turn.state {
        AgentTurnState::Failed => Some(turn.failure.clone().unwrap_or_else(|| outcome.into())),
        AgentTurnState::Cancelled => Some(outcome.to_string()),
        AgentTurnState::Running | AgentTurnState::Delivered | AgentTurnState::AwaitingReply => None,
    };
    let comment_id = turn.trigger_comment_id.as_deref();
    Ended { turn_id: &turn.id, comment_id, outcome, failure }
}

/// FIN-FR-DIMN: the end of a turn on the surface `intake`. The next input can
/// start then.
pub fn on_turn_ended<R: Runtime>(app: &AppHandle<R>, turn: &AgentTurn) {
    let Some(request_id) = request_of(&turn.origin.target) else { return };
    let Ok(home) = home(app) else { return };
    finish(app, &home, request_id, ended_of(turn));
    // This runs before the end of the turn is published, so the next one starts
    // on a thread of its own.
    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        with_turns(&app, |turns| start_next(&app, turns));
    });
}

/// FIN-FR-DIMN, FIN-FR-ULRB: keep and announce the end of a turn in a thread.
pub(super) fn finish<R: Runtime>(
    app: &AppHandle<R>,
    home: &FactoryHome,
    request_id: &str,
    ended: Ended<'_>,
) {
    let op = Op::start(app, &BUFFER, "end_intake_turn");
    let answers = |input: &Input| {
        ended.comment_id == Some(input.comment_id.as_str())
            || input.turn_id.as_deref() == Some(ended.turn_id)
    };
    match end(home, request_id, ended.failure.clone(), answers) {
        Ok(()) => {
            op.done(crate::log_fields! { "request" => request_id, "outcome" => ended.outcome })
        }
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
    emit_changed(app, request_id);
}

/// FIN-FR-DIMN: a restart of the application lost the turns that ran. Each of
/// their inputs starts again, one time.
pub fn recover<R: Runtime>(app: &AppHandle<R>, turns: &dyn Turns<R>) {
    let Ok(home) = home(app) else { return };
    // No input starts between the look at the turns and the change of the file.
    let turn = lock(&home, "turns");
    let held = turn.lock().unwrap_or_else(|p| p.into_inner());
    let Ok(file) = super::load(&home) else { return };
    let lost = |r: &&StoredRequest| {
        r.inputs.iter().any(|i| i.started) && !turns.runs_in(app, &r.discussion_id)
    };
    let ids: Vec<String> = file.requests.iter().filter(lost).map(|r| r.id.clone()).collect();
    for id in &ids {
        let _ = update(&home, |file| {
            let Some(request) = file.get_mut(id) else { return Ok(()) };
            for input in request.inputs.iter_mut().filter(|i| i.started) {
                input.started = false;
                input.turn_id = None;
                input.losses += 1;
            }
            let before = request.inputs.len();
            request.inputs.retain(|i| i.losses < MAX_LOSSES);
            if request.inputs.len() != before {
                request.failure = Some(FAIL_TURN_LOST.to_string());
            }
            Ok(())
        });
        emit_changed(app, id);
    }
    drop(held);
    start_next(app, turns);
}

/// FIN-FR-DIMN: what waits starts with the project.
pub fn on_project_opened<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    crate::project_scope::context::thread_spawn(move || {
        with_turns(&app, |turns| recover(&app, turns));
    });
}

/// Work with the turns of the application.
#[cfg(not(test))]
pub fn with_turns<R: Runtime, T>(_: &AppHandle<R>, work: impl FnOnce(&dyn Turns<R>) -> T) -> T {
    work(&LiveTurns)
}

/// The seam of a test that calls the tools over the real server.
#[cfg(test)]
pub struct TurnsSeam<R: Runtime>(pub std::sync::Arc<dyn Turns<R> + Send + Sync>);

/// [`with_turns`] through the seam of the test, where the test set one.
#[cfg(test)]
pub fn with_turns<R: Runtime, T>(app: &AppHandle<R>, work: impl FnOnce(&dyn Turns<R>) -> T) -> T {
    use tauri::Manager as _;
    match app.try_state::<TurnsSeam<R>>() {
        Some(seam) => work(seam.0.as_ref()),
        None => work(&LiveTurns),
    }
}
