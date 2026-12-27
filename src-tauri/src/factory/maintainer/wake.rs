//! MNT-FR-JDKX to MNT-FR-EBMO: a look for signals, and the event turn that a
//! new signal starts. The turn is a turn of the slot agent on a comment of the
//! application, as a reconcile pass has it (`RCN-reconcile.md` RCN-FR-NERN).

use std::sync::OnceLock;
use std::time::Duration;

use tauri::{AppHandle, Runtime};

use crate::agent_conversations::AgentTurnState;
use crate::comments::{self, DiscussionTarget, FactorySlot, FactorySurface, Participant};
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::oplog::Op;
use crate::factory::orchestrator::snapshot::Snapshot;
use crate::factory::orchestrator::store::{home, FactoryHome};
use crate::factory::FactoryError;
use crate::logging::{log_warn, Domain, LogBuffer, BUFFER};
use crate::project::OpenProject as _;
use crate::statistics::time::parse_instant_ms;

use super::awake;
use super::facts::read_facts;
use super::model::{EventTurn, MaintainerFile, SeenKey, Signal, SignalSubject};
use super::signals::{find, quiet_keys};
use super::triage::{self, Triage};
use super::{load, results, update};

/// MNT-FR-CDWI: the time between two looks while a turn is live.
const TICK: Duration = Duration::from_secs(60);
/// MNT-FR-DSGE: the rest between two event turns.
const REST_MS: i64 = 2 * 60 * 1000;

/// The instant of the first look of this process. An event turn that started
/// before it belongs to an earlier process, and nothing can end it any more.
fn process_start() -> &'static str {
    static STARTED: OnceLock<String> = OnceLock::new();
    STARTED.get_or_init(crate::notes::now_rfc3339_millis)
}

fn run_of(subject: &SignalSubject) -> Option<String> {
    match subject {
        SignalSubject::Run { run_id, .. } => Some(run_id.clone()),
        SignalSubject::Floor => None,
    }
}

/// MNT-FR-JDKX, MNT-FR-OUGV, MNT-FR-UAHW, MNT-FR-MJXL: put the signals that
/// stand now into the state. A new signal becomes pending. A pending signal that
/// stands no more goes with its key: it woke nobody, so it can come again, also
/// where a look with older facts dropped it. The `quiet` keys are kept and wake
/// nobody. The first look wakes for a live turn alone. Answers how many signals
/// are new.
pub(super) fn take_in(
    state: &mut MaintainerFile,
    standing: &[Signal],
    quiet: &[String],
    open_runs: &[String],
) -> usize {
    let first = !std::mem::replace(&mut state.started, true);
    let (pending, dropped): (Vec<Signal>, Vec<Signal>) = std::mem::take(&mut state.pending)
        .into_iter()
        .partition(|p| standing.iter().any(|s| s.key == p.key));
    state.pending = pending;
    // MNT-FR-JDKX: the keys of a run that is no latest run of an open item go.
    state.seen.retain(|s| {
        s.run_id.as_ref().is_none_or(|id| open_runs.contains(id))
            && !dropped.iter().any(|d| d.key == s.key)
    });
    let quiet: Vec<&String> = quiet.iter().filter(|key| !state.has_seen(key)).collect();
    state.seen.extend(quiet.into_iter().map(|key| SeenKey { key: key.clone(), run_id: None }));
    let mut added = 0;
    for signal in standing {
        if state.has_seen(&signal.key) {
            continue;
        }
        state.seen.push(SeenKey { key: signal.key.clone(), run_id: run_of(&signal.subject) });
        if !first || signal.kind.is_of_live_turn() {
            state.pending.push(signal.clone());
            added += 1;
        }
    }
    added
}

/// MNT-FR-UAHW, MNT-FR-DSGE: the signals of the next event turn: those of one
/// subject, the oldest signal first. A subject that `skip` names stays pending.
/// Empty while a turn runs and while the rest after the one before lasts.
pub(super) fn next_turn(
    state: &MaintainerFile,
    now: &str,
    skip: &dyn Fn(&SignalSubject) -> bool,
) -> Vec<Signal> {
    let rests = state.turn_ended_at.as_deref().is_some_and(|ended| {
        matches!((parse_instant_ms(now), parse_instant_ms(ended)), (Some(n), Some(e)) if n - e < REST_MS)
    });
    if state.turn.is_some() || rests {
        return Vec::new();
    }
    let Some(first) = state.pending.iter().find(|s| !skip(&s.subject)) else {
        return Vec::new();
    };
    state.pending.iter().filter(|s| s.subject.same_thread(&first.subject)).cloned().collect()
}

/// MNT-FR-RXLH: how the comment of an event turn starts. The prompt of the slot
/// names these words.
pub const EVENT_LEAD: &str = "An event of the Factory started this turn. The author did not write, and does not wait for an answer.";

/// MNT-FR-RXLH: the text of the comment.
pub(super) fn request_body(signals: &[Signal]) -> String {
    let lines: Vec<String> = signals.iter().map(|s| format!("- {}", s.text)).collect();
    format!("{EVENT_LEAD}\n\n{}", lines.join("\n"))
}

/// MNT-FR-OLPG: the start of the line of an event with nothing to do. The frontend finds
/// the row by it (FFL-FR-DWCR).
pub const QUIET_LEAD: &str = "Nothing to do: ";

fn quiet_body(body: &str, reason: &str) -> String {
    format!("{body}\n\n{QUIET_LEAD}{reason}")
}

/// AGS-FR-RQZE: the reason in a comment of an event with nothing to do.
pub fn quiet_reason(body: &str) -> Option<&str> {
    let (_, reason) = body.strip_prefix(EVENT_LEAD)?.rsplit_once(QUIET_LEAD)?;
    Some(reason.trim())
}

/// MNT-FR-DSGE: the discussions about one subject.
fn targets_of(subject: &SignalSubject) -> Vec<DiscussionTarget> {
    let on = |surface, subject: Option<&String>| DiscussionTarget::Factory {
        surface,
        subject: subject.cloned(),
    };
    match subject {
        SignalSubject::Floor => vec![on(FactorySurface::Floor, None)],
        SignalSubject::Run { run_id, .. } => {
            vec![on(FactorySurface::Run, Some(run_id)), on(FactorySurface::Failure, Some(run_id))]
        }
    }
}

fn target_of(signals: &[Signal]) -> DiscussionTarget {
    let (surface, subject) = match &signals[0].subject {
        SignalSubject::Floor => (FactorySurface::Floor, None),
        SignalSubject::Run { run_id, .. } => {
            let stopped = signals
                .iter()
                .any(|s| matches!(&s.subject, SignalSubject::Run { stopped: true, .. }));
            let surface = if stopped { FactorySurface::Failure } else { FactorySurface::Run };
            (surface, Some(run_id.clone()))
        }
    };
    DiscussionTarget::Factory { surface, subject }
}

/// What is done beside a look.
pub type Beside<R> = Box<dyn FnOnce(&dyn Waker<R>) + Send>;

/// What starts the turn of the slot agent. A test gives its own.
pub trait Waker<R: Runtime> {
    /// MNT-FR-AFGG: whether the slot has an available agent.
    fn has_agent(&self, app: &AppHandle<R>) -> bool;
    /// MNT-FR-DSGE: whether a turn of the agent runs in the discussion. It would
    /// take the comment of the event as a message, with its own cause.
    fn is_busy(&self, app: &AppHandle<R>, target: &DiscussionTarget) -> bool;
    /// Post the comment `comment_id` and start the turn. Answers the turn id.
    fn wake(
        &self,
        app: &AppHandle<R>,
        target: &DiscussionTarget,
        comment_id: &str,
        body: &str,
    ) -> Result<String, String>;
    /// MNT-FR-YOAL: ask if the agent must act.
    fn triage(&self, app: &AppHandle<R>, target: &DiscussionTarget, signals: &[Signal]) -> Triage;
    /// MNT-FR-OLPG: post the comment of an event with nothing to do.
    fn note(
        &self,
        app: &AppHandle<R>,
        target: &DiscussionTarget,
        comment_id: &str,
        body: &str,
    ) -> Result<(), String>;
    /// Do the work beside the look, which must not wait for a model.
    fn beside(&self, work: Beside<R>);
}

/// The discussion of the target, which is made where there is none.
fn thread_of<R: Runtime>(
    app: &AppHandle<R>,
    target: &DiscussionTarget,
) -> Result<(crate::fs::RootFs, comments::Discussion), String> {
    let store = app
        .open_project_state()
        .and_then(|p| p.require_store().ok())
        .ok_or_else(|| "no_project_open".to_string())?;
    let (surface, subject) =
        target.factory_owner().ok_or(comments::ERR_INVALID_FACTORY_TARGET.to_string())?;
    let line = crate::factory::discussions::opening_line(surface, subject);
    let (by, at) = (Participant::synthesis(), crate::notes::now_rfc3339());
    let stamp = comments::Stamp { by: &by, at: &at };
    let (thread, _) = comments::open_factory_discussion_in(&store, target, &line, stamp)?;
    Ok((store, thread))
}

/// MNT-FR-RXLH: post a comment of the application.
fn post<R: Runtime>(
    app: &AppHandle<R>,
    target: &DiscussionTarget,
    comment_id: &str,
    body: &str,
) -> Result<comments::Discussion, String> {
    let (store, thread) = thread_of(app, target)?;
    let (by, at) = (Participant::synthesis(), crate::notes::now_rfc3339());
    let thread = comments::append_agent_comment_with(
        &store,
        thread.log_ref(),
        &thread.id,
        comment_id.to_string(),
        body.to_string(),
        Vec::new(),
        comments::Stamp { by: &by, at: &at },
    )?;
    comments::emit_discussion_changed(app, &thread);
    Ok(thread)
}

pub struct LiveWaker;

impl<R: Runtime> Waker<R> for LiveWaker {
    fn has_agent(&self, app: &AppHandle<R>) -> bool {
        crate::factory::discussions::slot_agent(app, FactorySlot::Floor).is_some()
    }

    fn is_busy(&self, app: &AppHandle<R>, target: &DiscussionTarget) -> bool {
        // PMV-FR-VPTL: no turn starts while the project moves, so the signal waits.
        crate::project_move::moves_now(app)
            || crate::factory::discussions::slot_agent(app, FactorySlot::Floor).is_some_and(
                |agent| {
                    crate::agent_conversations::agent_turn_runs_on(app, target, &agent.nickname)
                },
            )
    }

    fn wake(
        &self,
        app: &AppHandle<R>,
        target: &DiscussionTarget,
        comment_id: &str,
        body: &str,
    ) -> Result<String, String> {
        let thread = post(app, target, comment_id, body)?;
        crate::factory::discussions::routing::dispatch_slot_turn(app, &thread, comment_id)
    }

    fn triage(&self, app: &AppHandle<R>, target: &DiscussionTarget, signals: &[Signal]) -> Triage {
        let thread = thread_of(app, target).ok().map(|(_, thread)| thread.id);
        triage::ask(app, target, signals, thread.as_deref())
    }

    fn note(
        &self,
        app: &AppHandle<R>,
        target: &DiscussionTarget,
        comment_id: &str,
        body: &str,
    ) -> Result<(), String> {
        post(app, target, comment_id, body).map(|_| ())
    }

    fn beside(&self, work: Beside<R>) {
        drop(crate::project_scope::context::thread_spawn(move || work(&LiveWaker)));
    }
}

/// MNT-FR-EBMO: a turn that gave nothing. `back` of its signals wait again.
fn warn_lost<R: Runtime>(app: &AppHandle<R>, turn: &EventTurn, code: &str, back: usize) {
    // MNT-FR-CHEN: a refusal that is no code is free text, so it is not logged.
    let code = FactoryError::passed_on(code).code;
    log_warn(
        app,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "maintainer event turn gave no answer",
        crate::log_fields! { "code" => &code, "signals" => turn.signals.len(), "back" => back },
    );
}

/// MNT-FR-UAHW to MNT-FR-EBMO: start the next event turn, where one is due.
fn start_turn<R: Runtime>(
    app: &AppHandle<R>,
    home: &FactoryHome,
    waker: &dyn Waker<R>,
    now: &str,
) -> Result<Option<usize>, FactoryError> {
    let busy = |subject: &SignalSubject| {
        targets_of(subject).iter().any(|target| waker.is_busy(app, target))
    };
    let due = next_turn(&load(home)?, now, &busy);
    let Some(subject) = due.first().map(|s| s.subject.clone()).filter(|_| waker.has_agent(app))
    else {
        return Ok(None);
    };
    let comment_id = crate::notes::new_note_id();
    // The turn is stored before the dispatch, so a second look starts none, and
    // the first tool call of the turn finds its cause.
    let signals = update(home, |state| {
        let signals = next_turn(state, now, &|other| !other.same_thread(&subject));
        if !signals.is_empty() {
            state.pending.retain(|p| !signals.iter().any(|s| s.key == p.key));
            state.turn = Some(EventTurn {
                turn_id: None,
                comment_id: comment_id.clone(),
                started_at: now.to_string(),
                signals: signals.iter().map(|s| s.key.clone()).collect(),
                taken: signals.clone(),
            });
        }
        Ok(signals)
    })?;
    if signals.is_empty() {
        return Ok(None);
    }
    let count = signals.len();
    let (app, home, now) = (app.clone(), home.clone(), now.to_string());
    waker.beside(Box::new(move |waker| {
        let op = Op::start(&app, &BUFFER, "start_event_turn");
        match carry_out(&app, &home, waker, &signals, &comment_id, &now) {
            Ok(outcome) => op.done(crate::log_fields! {
                "outcome" => outcome, "signals" => signals.len()
            }),
            Err(e) => {
                let _ = op.refuse(e);
            }
        }
    }));
    Ok(Some(count))
}

/// MNT-FR-YOAL to MNT-FR-MLLC, MNT-FR-RXLH: the triage of the signals that a turn took,
/// and the turn where the agent must act.
fn carry_out<R: Runtime>(
    app: &AppHandle<R>,
    home: &FactoryHome,
    waker: &dyn Waker<R>,
    signals: &[Signal],
    comment_id: &str,
    now: &str,
) -> Result<&'static str, FactoryError> {
    let target = target_of(signals);
    let body = request_body(signals);
    // The turn that is ours, which the end of the application or of the turn can take.
    let ours = |turn: &mut EventTurn| turn.comment_id == comment_id;
    if let Triage::Nothing(reason) = waker.triage(app, &target, signals) {
        let noted = waker.note(app, &target, comment_id, &quiet_body(&body, &reason));
        update(home, |state| Ok(state.turn.take_if(ours).is_some()))?;
        return Ok(if noted.is_ok() { "nothing_to_do" } else { "not_noted" });
    }
    // MNT-FR-DSGE: the author can have written during the triage.
    if targets_of(&signals[0].subject).iter().any(|target| waker.is_busy(app, target)) {
        update(home, |state| {
            if state.turn.take_if(ours).is_some() {
                state.pending.splice(0..0, signals.iter().cloned());
            }
            Ok(())
        })?;
        return Ok("waits");
    }
    let started = waker.wake(app, &target, comment_id, &body);
    update(home, |state| {
        // The turn can end before its id is stored; `on_turn_ended` then took it.
        let Some(turn) = state.turn.as_mut().filter(|t| t.comment_id == comment_id) else {
            return Ok(());
        };
        match &started {
            Ok(turn_id) => turn.turn_id = Some(turn_id.clone()),
            Err(code) => {
                warn_lost(app, turn, code, 0);
                state.turn = None;
                state.turn_ended_at = Some(now.to_string());
            }
        }
        Ok(())
    })?;
    Ok(if started.is_ok() { "started" } else { "refused" })
}

/// MNT-FR-XHNT, MNT-FR-QUKN: a test event of the floor, on the calling thread. It
/// touches no Factory state, so its turn has no cause and each of its actions is
/// refused. Answers the turn, or `None` where nothing is to do. The error is a code.
pub fn send_test_event<R: Runtime>(
    app: &AppHandle<R>,
    waker: &dyn Waker<R>,
    text: &str,
) -> Result<Option<String>, String> {
    let op = Op::start(app, &BUFFER, "send_test_event");
    let target = DiscussionTarget::floor();
    let run = || {
        if !waker.has_agent(app) {
            return Err(crate::factory::discussions::routing::FAIL_SLOT_AGENT_UNAVAILABLE.into());
        }
        let is_free = || match waker.is_busy(app, &target) {
            true => Err("busy".to_string()),
            false => Ok(()),
        };
        is_free()?;
        // Only the text of it is read. The kind and the key go nowhere.
        let event = [Signal {
            kind: super::model::SignalKind::ItemStuck,
            subject: SignalSubject::Floor,
            key: "test".into(),
            text: text.into(),
            retried: false,
        }];
        let (body, comment_id) = (request_body(&event), crate::notes::new_note_id());
        if let Triage::Nothing(reason) = waker.triage(app, &target, &event) {
            return waker
                .note(app, &target, &comment_id, &quiet_body(&body, &reason))
                .map(|()| None);
        }
        // The author can have written during the triage.
        is_free()?;
        waker.wake(app, &target, &comment_id, &body).map(Some)
    };
    match run() {
        Ok(started) => {
            op.done(crate::log_fields! { "started" => started.is_some() });
            Ok(started)
        }
        Err(code) => {
            let _ = op.refuse(FactoryError::passed_on(&code));
            Err(code)
        }
    }
}

/// MNT-FR-CDWI: one look for signals on the calling thread, with the snapshot
/// that the caller read.
pub fn look_with<R: Runtime>(
    app: &AppHandle<R>,
    buffer: &'static LogBuffer,
    snapshot: &Snapshot,
    waker: &dyn Waker<R>,
    now: &str,
) {
    let began = process_start();
    let home = &snapshot.home;
    // MNT-FR-RWWD, MNT-FR-OUGV: with the setting off, nothing is found, and the
    // next look with it on is a first look again.
    if !snapshot.settings.maintainer_acts {
        if load(home).is_ok_and(|s| s.started) {
            let _ = update(home, |state| {
                state.started = false;
                state.pending.clear();
                Ok(())
            });
        }
        return;
    }
    let op = Op::start(app, buffer, "look_for_signals");
    let run = || {
        let facts = read_facts(app, snapshot, awake::since());
        let standing = find(&facts);
        let quiet = quiet_keys(&facts);
        let open_runs: Vec<String> = facts.runs.iter().map(|r| r.run_id.clone()).collect();
        let (added, settled) = update(home, |state| {
            if let Some(turn) = state.turn.take_if(|t| t.started_at.as_str() < began) {
                let back = state.give_back(&turn);
                warn_lost(app, &turn, "application_stopped", back);
            }
            let settled = results::settle(&mut state.actions, &facts, now);
            Ok((take_in(state, &standing, &quiet, &open_runs), settled))
        })?;
        if !settled.is_empty() {
            super::emit_changed(app);
            results::remember(app, &settled);
        }
        Ok((added, start_turn(app, home, waker, now)?))
    };
    match run() {
        Ok((0, None)) => {}
        Ok((added, started)) => op.done(crate::log_fields! {
            "new" => added, "started" => started.is_some(), "signals" => started.unwrap_or(0)
        }),
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
}

/// MNT-FR-CDWI: the look of an orchestrator pass.
pub fn look_for_signals<R: Runtime>(app: &AppHandle<R>, snapshot: &Snapshot) {
    // Before `now`: a turn that this process starts must not read as older.
    process_start();
    let now = crate::notes::now_rfc3339_millis();
    look_with(app, &BUFFER, snapshot, &LiveWaker, &now);
}

/// MNT-FR-DSGE, MNT-FR-EBMO: the turn `turn_id` ended. Where it is the event
/// turn, the next one can start after the rest.
pub fn on_turn_ended<R: Runtime>(
    app: &AppHandle<R>,
    turn_id: &str,
    comment_id: Option<&str>,
    ended: AgentTurnState,
    failure: Option<&str>,
) {
    let Ok(home) = home(app) else { return };
    let ours = |turn: &EventTurn| {
        turn.turn_id.as_deref() == Some(turn_id) || comment_id == Some(turn.comment_id.as_str())
    };
    if !load(&home).is_ok_and(|s| s.turn.as_ref().is_some_and(ours)) {
        return;
    }
    let op = Op::start(app, &BUFFER, "end_event_turn");
    let result = update(&home, |state| {
        let turn = state.turn.take_if(|t| ours(t));
        state.turn_ended_at = Some(crate::notes::now_rfc3339_millis());
        // MNT-FR-EBMO: a lost connection says nothing about the signals.
        let lost = ended == AgentTurnState::Failed
            && failure.is_some_and(crate::agent_conversations::is_recoverable);
        let back = turn.as_ref().filter(|_| lost).map_or(0, |turn| state.give_back(turn));
        Ok(turn.map(|turn| (turn, back)))
    });
    match result {
        Ok(turn) => {
            let gave_nothing = matches!(ended, AgentTurnState::Failed | AgentTurnState::Cancelled);
            if let Some((turn, back)) = turn.filter(|_| gave_nothing) {
                warn_lost(app, &turn, failure.unwrap_or(ended.as_str()), back);
            }
            op.done(crate::log_fields! { "outcome" => ended.as_str() });
        }
        Err(e) => {
            let _ = op.refuse(e);
        }
    }
}

/// MNT-FR-CDWI: whether the open project needs a look with no event: a turn
/// works, a signal waits, or an action has no result yet.
fn needs_look<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Ok(root) = crate::factory::settings::project_root(app) else { return false };
    if !crate::factory::settings::read_record(&root).is_ok_and(|r| r.maintainer_acts) {
        return false;
    }
    crate::graduation::any_run_in_a_turn(app)
        || home(app).and_then(|h| load(&h)).is_ok_and(|s| {
            let now = crate::notes::now_rfc3339_millis();
            !s.pending.is_empty() || s.actions.iter().any(|a| results::waits(a, &now))
        })
}

/// MNT-FR-CDWI: start the timer of the looks. Called once at application setup.
pub fn start_timer<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    crate::project_scope::context::spawn(async move {
        let mut ticker = tokio::time::interval(TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            awake::tick();
            let app = app.clone();
            // The look reads files, so it does not stand on the timer.
            let _ = tauri::async_runtime::spawn_blocking(move || {
                crate::project_scope::for_each_project(&app, || {
                    if !needs_look(&app) {
                        return;
                    }
                    if let Ok(snapshot) = Snapshot::take(&app, &LiveEffects) {
                        look_for_signals(&app, &snapshot);
                    }
                });
            })
            .await;
            // A long look is no sleep of the machine.
            awake::tick();
        }
    });
}
