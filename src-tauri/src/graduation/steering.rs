//! Run steering (`RST-run-steering.md`): the run's steering log, the two
//! commands of the author, and the inbox the executor reads.
//!
//! The process holds the log of each run that was steered, as it holds the
//! live turn (`live_turn.rs`): the loop has its own copy of the run, and a
//! command has another. Every read and every write of a run takes the log
//! from here (`overlay`), so no copy loses an entry or brings back an old
//! state. The log is written durably with the run record (RST-FR-VYNG).
//!
//! A command first stages its change: a save writes the staged entry, and
//! the executor does not see it. Only a durable change goes into the log
//! (`settle`), so the executor never takes an entry that a failed save left
//! out of the record, and a refusal records nothing.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use tokio::sync::watch;

use super::live_turn::SteeringEntry;
use super::*;
use crate::implementation_agents::{
    SteeringInbox, SteeringMessage, SteeringMode, SteeringSender, SteeringWait,
};
use crate::project_scope::events::EmitToProject;

/// RST-FR-MWAE: the trimmed text is empty.
pub const ERR_TEXT_EMPTY: &str = "text_empty";
/// RST-FR-MWAE: the trimmed text is longer than the limit.
pub const ERR_TEXT_TOO_LONG: &str = "text_too_long";
/// RST-FR-BXLC: no turn of the run is live.
pub const ERR_NO_LIVE_TURN: &str = "no_live_turn";
/// RST-FR-BXLC: the live turn runs on an agent CLI.
pub const ERR_STEERING_UNSUPPORTED: &str = "steering_unsupported";
/// RST-FR-WQFY: the entry is not `queued`.
pub const ERR_NOT_QUEUED: &str = "not_queued";
/// RST-FR-WQFY: the run holds no entry with this id.
pub const ERR_STEERING_NOT_FOUND: &str = "not_found";

/// RST-FR-MWAE: the most characters a steering text holds.
pub const STEERING_TEXT_LIMIT: usize = 8000;

/// RST-FR-TIYN: the states of an entry.
pub const STATE_QUEUED: &str = "queued";
pub const STATE_DELIVERED: &str = "delivered";
pub const STATE_WITHDRAWN: &str = "withdrawn";
pub const STATE_UNDELIVERED: &str = "undelivered";

/// RST-FR-NUZP: an entry of a run's steering log changed.
pub const GRADUATION_STEERING_CHANGED: &str = "graduation-steering-changed";

/// RST-FR-NUZP: the event names the run, the entry, and the state. It holds
/// no text. The names are camelCase, as every event of the application.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteeringChangedPayload {
    pub run_id: String,
    pub steering_id: String,
    pub state: String,
}

/// The log of one run, and the signal of a new entry.
struct RunLog {
    entries: Vec<SteeringEntry>,
    /// RST-FR-VYNG: the change of a command that is not durable yet: a new
    /// entry, or an entry as the command changes it. A save writes it, and
    /// the executor does not take it.
    staged: Vec<SteeringEntry>,
    wake: watch::Sender<u64>,
}

impl RunLog {
    fn new(entries: Vec<SteeringEntry>) -> Self {
        RunLog { entries, staged: Vec::new(), wake: watch::channel(0).0 }
    }

    /// The log as a save writes it: the entries with each staged change.
    fn view(&self) -> Vec<SteeringEntry> {
        let mut view = self.entries.clone();
        for change in &self.staged {
            match view.iter_mut().find(|e| e.id == change.id) {
                Some(entry) => *entry = change.clone(),
                None => view.push(change.clone()),
            }
        }
        view
    }

    fn is_staged(&self, id: &str) -> bool {
        self.staged.iter().any(|e| e.id == id)
    }

    /// RST-FR-HQZO: an `interrupt` entry waits that the executor can take.
    fn interrupt_waits(&self) -> bool {
        self.entries.iter().any(|e| {
            e.state == STATE_QUEUED
                && e.mode == SteeringMode::Interrupt.as_str()
                && !self.is_staged(&e.id)
        })
    }
}

/// The steering logs of this process, by run id.
static LOGS: LazyLock<Mutex<HashMap<String, RunLog>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn logs() -> std::sync::MutexGuard<'static, HashMap<String, RunLog>> {
    LOGS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The log of `run`, seeded from its record where this process holds none.
fn log_of<'a>(held: &'a mut HashMap<String, RunLog>, run: &GraduationRun) -> &'a mut RunLog {
    held.entry(run.id.clone()).or_insert_with(|| RunLog::new(run.steering.clone()))
}

/// RST-FR-VYNG: give `run` the log this process holds for it. The log of a
/// run that ended is written one last time and then let go.
pub(super) fn overlay(run: &mut GraduationRun) {
    let mut held = logs();
    let Some(log) = held.get(&run.id) else { return };
    run.steering = log.view();
    if run.state.is_terminal() {
        held.remove(&run.id);
    }
}

/// The entry with `id`, changed to `state` where it is `queued`. `None`
/// where the log holds no such entry; `Err` with the state it holds where it
/// is not `queued` (RST-FR-TIYN).
fn move_queued(
    log: &mut RunLog,
    id: &str,
    state: &str,
) -> Option<Result<SteeringEntry, SteeringEntry>> {
    let entry = log.entries.iter_mut().find(|e| e.id == id)?;
    if entry.state != STATE_QUEUED {
        return Some(Err(entry.clone()));
    }
    entry.state = state.to_string();
    if state == STATE_DELIVERED {
        entry.delivered_at = Some(crate::notes::now_rfc3339_millis());
    }
    let mut moved = entry.clone();
    if state == STATE_DELIVERED {
        // RST-FR-ADRQ: the delivery order does not depend on the clock.
        let last = log.entries.iter().filter_map(|e| e.delivery_seq).max().unwrap_or(0);
        moved.delivery_seq = Some(last + 1);
        if let Some(entry) = log.entries.iter_mut().find(|e| e.id == id) {
            entry.delivery_seq = moved.delivery_seq;
        }
    }
    Some(Ok(moved))
}

/// RST-FR-VYNG: stage `change` for the log of `run`. A save writes it from
/// now on, and the executor does not take it.
pub(super) fn stage(run: &GraduationRun, change: SteeringEntry) {
    let mut held = logs();
    let log = log_of(&mut held, run);
    log.staged.retain(|e| e.id != change.id);
    log.staged.push(change);
}

/// RST-FR-WQFY, RST-FR-TIYN: stage the withdrawal of entry `id`, and return
/// the entry as the withdrawal changes it. The check and the stage are one
/// step, so the executor cannot take the entry between them. `Err` holds the
/// refusal and the mode of the entry.
fn stage_withdrawal(
    run: &GraduationRun,
    id: &str,
) -> Result<SteeringEntry, (&'static str, String)> {
    let mut held = logs();
    let log = log_of(&mut held, run);
    let Some(entry) = log.entries.iter().find(|e| e.id == id) else {
        return Err((ERR_STEERING_NOT_FOUND, String::new()));
    };
    if entry.state != STATE_QUEUED || log.is_staged(id) {
        return Err((ERR_NOT_QUEUED, entry.mode.clone()));
    }
    let change = SteeringEntry { state: STATE_WITHDRAWN.to_string(), ..entry.clone() };
    log.staged.push(change.clone());
    Ok(change)
}

/// RST-FR-VYNG, RST-FR-KCPL: drop the staged change of entry `id`, whose
/// save failed. A save of the executor can have written the staged change
/// meanwhile, so the live fields of the record are written again without
/// it. A turn that ended while the save ran left a staged withdrawal
/// `queued`; that entry becomes `undelivered`.
pub(super) fn discard<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, id: &str) {
    settle(run_id, id, false);
    if !super::live_turn::is_live(run_id) {
        undeliver_queued(app, run_id);
    }
    // A failure is logged there.
    let _ = runs::save_live_fields(app, run_id, "discard_steering");
}

/// RST-FR-VYNG: end the staged change of entry `id`. Where `durable` is
/// true, the change goes into the log and the executor can take the entry;
/// the entry as the log holds it is returned. Else the change is dropped,
/// and nothing is recorded.
fn settle(run_id: &str, id: &str, durable: bool) -> Option<SteeringEntry> {
    let mut held = logs();
    let log = held.get_mut(run_id)?;
    let at = log.staged.iter().position(|e| e.id == id)?;
    let change = log.staged.remove(at);
    let settled = durable.then(|| {
        match log.entries.iter_mut().find(|e| e.id == id) {
            Some(entry) => *entry = change.clone(),
            None => log.entries.push(change.clone()),
        }
        change
    });
    // An entry that is takeable again, or new, can end a wait.
    log.wake.send_modify(|count| *count += 1);
    settled
}

/// RST-FR-TIYN, RST-FR-ZNEV, RST-FR-GFPS: the next `queued` entry to send:
/// the first `interrupt` entry in submission order, else, where `after_step`
/// is true, the first `after_step` entry. An entry that a command changes
/// now is not taken (RST-FR-VYNG).
fn next_queued(log: &RunLog, after_step: bool) -> Option<String> {
    let queued = |mode: SteeringMode| {
        log.entries
            .iter()
            .find(|e| e.state == STATE_QUEUED && e.mode == mode.as_str() && !log.is_staged(&e.id))
    };
    queued(SteeringMode::Interrupt)
        .or_else(|| if after_step { queued(SteeringMode::AfterStep) } else { None })
        .map(|e| e.id.clone())
}

/// RST-FR-NUZP: tell the frontend that an entry changed.
fn announce<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, entry: &SteeringEntry) {
    let _ = app.emit_project(
        GRADUATION_STEERING_CHANGED,
        SteeringChangedPayload {
            run_id: run_id.to_string(),
            steering_id: entry.id.clone(),
            state: entry.state.clone(),
        },
    );
}

/// RST-FR-RJIM: one `graduation` record for each command. It names the run,
/// the entry, the mode, and the outcome code, and holds no text.
fn log_command<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    command: &str,
    run_id: &str,
    entry: (&str, &str),
    outcome: &str,
) {
    let (steering_id, mode) = entry;
    let fields = log_fields! {
        "command" => command,
        "run_id" => run_id,
        "steering_id" => steering_id,
        "mode" => mode,
        "outcome" => outcome,
    };
    let domains = [Domain::Ai, Domain::Backend];
    if outcome == "queued" || outcome == "withdrawn" {
        logging::log_info(app, &BUFFER, &domains, "graduation steering command", fields);
    } else {
        logging::log_warn(app, &BUFFER, &domains, "graduation steering command refused", fields);
    }
}

/// RST-FR-MWAE: the trimmed text, or the refusal.
pub(crate) fn checked_text(text: &str) -> Result<String, &'static str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(ERR_TEXT_EMPTY);
    }
    if trimmed.chars().count() > STEERING_TEXT_LIMIT {
        return Err(ERR_TEXT_TOO_LONG);
    }
    Ok(trimmed.to_string())
}

/// Read the run for a command. An unknown run is `run_not_found`.
fn command_run<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<GraduationRun, String> {
    runs::load_run(app, run_id).map_err(|error| {
        if error == ERR_UNKNOWN_RUN {
            super::permissions::ERR_RUN_NOT_FOUND.to_string()
        } else {
            error
        }
    })
}

/// RST-FR-MWAE, RST-FR-BXLC, RST-FR-ODKU, RST-FR-VYNG, RST-FR-NUZP,
/// RST-FR-RJIM: add one entry to the run's steering log and return it. A
/// refusal records nothing.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn steer_graduation_turn<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    text: String,
    mode: SteeringMode,
) -> Result<SteeringEntry, String> {
    steer(app, run_id, text, mode, SteeringSender::Author)
}

/// RST-FR-GQSE, MNT-FR-BBBF: a message to a turn that the Maintainer may not
/// steer.
pub const ERR_NOT_A_WORK_TURN: &str = "not_a_work_turn";

/// RST-FR-GQSE: whether a turn of this kind takes the text of the Maintainer. A
/// review does not, so that no agent changes a verdict from outside.
pub(crate) fn takes_maintainer_text(turn_kind: &str) -> bool {
    !turn_kind.contains("review")
}

/// RST-FR-GQSE: in-process `steer_from_maintainer(run_id, text, mode)`.
pub fn steer_from_maintainer<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    text: &str,
    mode: SteeringMode,
) -> Result<SteeringEntry, String> {
    steer(app.clone(), run_id.into(), text.into(), mode, SteeringSender::Maintainer)
}

/// EDN-FR-JNTL: a message that follows from an act of the author on another surface.
pub fn steer_from_author<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    text: &str,
    mode: SteeringMode,
) -> Result<SteeringEntry, String> {
    steer(app.clone(), run_id.into(), text.into(), mode, SteeringSender::Author)
}

/// The one way into the steering log, for each sender.
fn steer<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    text: String,
    mode: SteeringMode,
    by: SteeringSender,
) -> Result<SteeringEntry, String> {
    const COMMAND: &str = "steer_graduation_turn";
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let refuse = |code: &str| {
        log_command(&app, COMMAND, &run_id, ("", mode.as_str()), code);
        code.to_string()
    };
    let mut run = command_run(&app, &run_id).map_err(|code| refuse(&code))?;
    let text = checked_text(&text).map_err(refuse)?;
    // RST-FR-BXLC: a run is steerable while a protocol turn of it is live.
    // MNT-FR-ZDRT: the Maintainer writes to no run that waits for the author.
    let maintainer = by == SteeringSender::Maintainer;
    if maintainer && (run.live_turn.is_none() || !waits_for_nobody(&run)) {
        return Err(refuse(ERR_RUN_STATE_NOT_PERMITTED));
    }
    let live = run.live_turn.clone().ok_or_else(|| refuse(ERR_NO_LIVE_TURN))?;
    if !live.steerable {
        return Err(refuse(ERR_STEERING_UNSUPPORTED));
    }
    if maintainer && !matches!(live.turn_kind.as_str(), "work" | "merge_work") {
        return Err(refuse(ERR_NOT_A_WORK_TURN));
    }
    let entry = SteeringEntry {
        id: crate::notes::new_note_id(),
        text,
        mode: mode.as_str().to_string(),
        by,
        state: STATE_QUEUED.to_string(),
        turn_kind: live.turn_kind.clone(),
        pass: run.pass(),
        submitted_at: crate::notes::now_rfc3339_millis(),
        delivered_at: None,
        delivery_seq: None,
    };
    // RST-FR-VYNG: durable before the command returns, and before the
    // executor can take it. A failed save records nothing.
    stage(&run, entry.clone());
    let saved = runs::save_run_logged(&app, &mut run, "steer");
    if saved.is_err() {
        discard(&app, &run_id, &entry.id);
    }
    saved?;
    let settled = settle(&run_id, &entry.id, true);
    // RST-FR-KCPL: the turn can end while the save runs, so the entry is
    // returned and announced as the log holds it.
    let entry = settled.unwrap_or(entry);
    announce(&app, &run_id, &entry);
    log_command(&app, COMMAND, &run_id, (&entry.id, mode.as_str()), STATE_QUEUED);
    Ok(entry)
}

/// RST-FR-WQFY, RST-FR-VYNG, RST-FR-NUZP, RST-FR-RJIM: set a `queued` entry
/// to `withdrawn` and return it.
#[project_scope_macros::project_scoped]
#[project_scope_macros::blocking_command]
pub fn withdraw_graduation_steering<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    run_id: String,
    steering_id: String,
) -> Result<SteeringEntry, String> {
    const COMMAND: &str = "withdraw_graduation_steering";
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let refuse = |code: &str, mode: &str| {
        log_command(&app, COMMAND, &run_id, (&steering_id, mode), code);
        code.to_string()
    };
    let mut run = command_run(&app, &run_id).map_err(|code| refuse(&code, ""))?;
    // RST-FR-TIYN: the change is made on a copy of the entry. The log
    // changes only when the change is durable (`settle`).
    let entry = stage_withdrawal(&run, &steering_id).map_err(|(code, mode)| refuse(code, &mode))?;
    let saved = runs::save_run_logged(&app, &mut run, "withdraw_steering");
    if saved.is_err() {
        discard(&app, &run_id, &entry.id);
    }
    saved?;
    settle(&run_id, &entry.id, true);
    announce(&app, &run_id, &entry);
    log_command(&app, COMMAND, &run_id, (&entry.id, &entry.mode), STATE_WITHDRAWN);
    Ok(entry)
}

/// RST-FR-KCPL: the turn ended, or the run was paused: every `queued` entry
/// becomes `undelivered`. The caller writes the run next.
pub(crate) fn undeliver_queued<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str) {
    let changed: Vec<SteeringEntry> = {
        let mut held = logs();
        let Some(log) = held.get_mut(run_id) else { return };
        // A new entry that a command stages is not announced here: the
        // command announces it as it settles.
        for staged in log.staged.iter_mut().filter(|e| e.state == STATE_QUEUED) {
            staged.state = STATE_UNDELIVERED.to_string();
        }
        // An entry that a command withdraws is left to the command.
        let staged: Vec<String> = log.staged.iter().map(|e| e.id.clone()).collect();
        log.entries
            .iter_mut()
            .filter(|e| e.state == STATE_QUEUED && !staged.contains(&e.id))
            .map(|e| {
                e.state = STATE_UNDELIVERED.to_string();
                e.clone()
            })
            .collect()
    };
    if changed.is_empty() {
        return;
    }
    for entry in &changed {
        announce(app, run_id, entry);
    }
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Ai, Domain::Backend],
        "graduation steering left undelivered",
        log_fields! { "run_id" => run_id, "count" => changed.len() },
    );
}

/// RBU-FR-TRVF: deliver the queued messages that the author submitted during a
/// turn of `turn_kind`. The caller writes the run next.
pub(crate) fn deliver_queued_of_author<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    turn_kind: &str,
) {
    let delivered: Vec<SteeringEntry> = {
        let mut held = logs();
        let Some(log) = held.get_mut(run_id) else { return };
        let ids: Vec<String> = log
            .entries
            .iter()
            .filter(|e| e.state == STATE_QUEUED && !log.is_staged(&e.id))
            .filter(|e| e.by == SteeringSender::Author && e.turn_kind == turn_kind)
            .map(|e| e.id.clone())
            .collect();
        ids.iter().filter_map(|id| move_queued(log, id, STATE_DELIVERED)?.ok()).collect()
    };
    for entry in &delivered {
        announce(app, run_id, entry);
    }
}

/// EAC-FR-KDWQ / RST: the steering inbox of one run's turn.
pub struct GraduationSteeringInbox<R: tauri::Runtime> {
    pub app: tauri::AppHandle<R>,
    pub run_id: String,
}

/// RST: the inbox of the turn that `run` dispatches now. An entry that is
/// still `queued` from an earlier turn, for example after a relaunch, is
/// `undelivered` first (RST-FR-KCPL).
pub(crate) fn inbox_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> std::sync::Arc<dyn SteeringInbox> {
    {
        let mut held = logs();
        log_of(&mut held, run);
    }
    undeliver_queued(app, &run.id);
    std::sync::Arc::new(GraduationSteeringInbox { app: app.clone(), run_id: run.id.clone() })
}

impl<R: tauri::Runtime> GraduationSteeringInbox<R> {
    /// RST-FR-VYNG: write the log to the run record, so every reader gets
    /// the change. Only the live fields are written (`runs::save_live_fields`),
    /// so no change of a command is lost. A failure is logged there; the turn
    /// goes on.
    fn persist(&self) {
        let _ = runs::save_live_fields(&self.app, &self.run_id, "deliver_steering");
    }
}

impl<R: tauri::Runtime> SteeringInbox for GraduationSteeringInbox<R> {
    fn interrupt_waits(&self) -> SteeringWait {
        let run_id = self.run_id.clone();
        let receiver = logs().get(&run_id).map(|log| log.wake.subscribe());
        Box::pin(async move {
            let Some(mut receiver) = receiver else {
                return std::future::pending().await;
            };
            loop {
                receiver.borrow_and_update();
                let waits = logs().get(&run_id).is_some_and(RunLog::interrupt_waits);
                if waits {
                    return;
                }
                if receiver.changed().await.is_err() {
                    return std::future::pending().await;
                }
            }
        })
    }

    fn take(&self, after_step: bool) -> Option<SteeringMessage> {
        let entry = {
            let mut held = logs();
            let log = held.get_mut(&self.run_id)?;
            let id = next_queued(log, after_step)?;
            move_queued(log, &id, STATE_DELIVERED)?.ok()?
        };
        self.persist();
        announce(&self.app, &self.run_id, &entry);
        let mode = match entry.mode.as_str() {
            "after_step" => SteeringMode::AfterStep,
            _ => SteeringMode::Interrupt,
        };
        Some(SteeringMessage { id: entry.id, text: entry.text, mode, by: entry.by })
    }
}

/// RST-FR-SDEN: add the text of a restart to the log of `run` as an entry that
/// is delivered already. The caller writes the run next. Answers the entry id.
pub(super) fn add_restart_note(run: &GraduationRun, text: &str, turn_kind: &str) -> String {
    let now = crate::notes::now_rfc3339_millis();
    let mut held = logs();
    let log = log_of(&mut held, run);
    let last = log.entries.iter().filter_map(|e| e.delivery_seq).max().unwrap_or(0);
    let entry = SteeringEntry {
        id: crate::notes::new_note_id(),
        text: text.to_string(),
        mode: SteeringMode::Interrupt.as_str().to_string(),
        by: SteeringSender::Maintainer,
        state: STATE_DELIVERED.to_string(),
        turn_kind: turn_kind.to_string(),
        pass: run.pass(),
        submitted_at: now.clone(),
        delivered_at: Some(now),
        delivery_seq: Some(last + 1),
    };
    let id = entry.id.clone();
    log.entries.push(entry);
    id
}

/// RST-FR-SDEN: take an entry out again, where the restart did not happen.
pub(super) fn drop_entry(run_id: &str, id: &str) {
    if let Some(log) = logs().get_mut(run_id) {
        log.entries.retain(|e| e.id != id);
    }
}

/// RST-FR-NUZP: tell the frontend that the entry `id` is in the log.
pub(super) fn announce_entry<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run_id: &str, id: &str) {
    let entry = logs().get(run_id).and_then(|log| log.entries.iter().find(|e| e.id == id).cloned());
    if let Some(entry) = entry {
        announce(app, run_id, &entry);
    }
}

/// RAM-FR-QBZZ: how many entries of the run's steering log wait to be read.
pub(crate) fn queued_count(run_id: &str) -> usize {
    logs().get(run_id).map_or(0, |log| {
        log.entries.iter().filter(|e| e.state == STATE_QUEUED && !log.is_staged(&e.id)).count()
    })
}

/// RST-FR-ADRQ: the delivered entries of the log, in delivery order, for the
/// structured input of a turn. The order is the delivery sequence. An entry
/// of an earlier version has none: it comes first, in the order of its
/// delivery time.
pub(crate) fn delivered_in_order(run: &GraduationRun) -> Vec<&SteeringEntry> {
    let mut delivered: Vec<&SteeringEntry> =
        run.steering.iter().filter(|e| e.state == STATE_DELIVERED).collect();
    delivered.sort_by(|a, b| {
        (a.delivery_seq.is_some(), a.delivery_seq, &a.delivered_at).cmp(&(
            b.delivery_seq.is_some(),
            b.delivery_seq,
            &b.delivered_at,
        ))
    });
    delivered
}

/// RST-FR-ADRQ, RST-FR-GQSE: the delivered entries that a turn of this kind
/// reads.
pub(crate) fn delivered_for<'a>(run: &'a GraduationRun, turn_kind: &str) -> Vec<&'a SteeringEntry> {
    let mut entries = delivered_in_order(run);
    if !takes_maintainer_text(turn_kind) {
        entries.retain(|e| e.by == SteeringSender::Author);
    }
    entries
}

#[cfg(test)]
mod staged_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, mode: &str, state: &str) -> SteeringEntry {
        SteeringEntry {
            id: id.into(),
            text: format!("text {id}"),
            mode: mode.into(),
            by: SteeringSender::Author,
            state: state.into(),
            turn_kind: "work".into(),
            pass: 1,
            submitted_at: "2026-12-18T10:00:00.000Z".into(),
            delivered_at: None,
            delivery_seq: None,
        }
    }

    // RST-FR-ZNEV, RST-FR-GFPS: an `interrupt` entry comes before the
    // `after_step` entries that wait, and entries of one mode come in
    // submission order. An `after_step` entry waits for a normal end.
    #[test]
    fn interrupt_entries_come_first_and_each_mode_keeps_its_order() {
        let log = RunLog::new(vec![
            entry("a1", "after_step", STATE_QUEUED),
            entry("i1", "interrupt", STATE_QUEUED),
            entry("a2", "after_step", STATE_QUEUED),
            entry("i2", "interrupt", STATE_QUEUED),
        ]);
        assert_eq!(next_queued(&log, true).as_deref(), Some("i1"));
        assert_eq!(next_queued(&log, false).as_deref(), Some("i1"));
        let only_after = RunLog::new(vec![
            entry("a1", "after_step", STATE_WITHDRAWN),
            entry("a2", "after_step", STATE_QUEUED),
        ]);
        assert_eq!(next_queued(&only_after, true).as_deref(), Some("a2"));
        assert_eq!(next_queued(&only_after, false), None);
    }

    // RST-FR-TIYN: only a `queued` entry moves; a moved entry never changes
    // again. Delivery sets the delivery time.
    #[test]
    fn only_a_queued_entry_moves() {
        let mut log = RunLog::new(vec![entry("s1", "interrupt", STATE_QUEUED)]);
        let delivered = move_queued(&mut log, "s1", STATE_DELIVERED).unwrap().unwrap();
        assert_eq!(delivered.state, STATE_DELIVERED);
        assert!(delivered.delivered_at.is_some());
        for state in [STATE_WITHDRAWN, STATE_UNDELIVERED, STATE_DELIVERED] {
            let held = move_queued(&mut log, "s1", state).unwrap().unwrap_err();
            assert_eq!(held.state, STATE_DELIVERED);
        }
        assert!(move_queued(&mut log, "s9", STATE_WITHDRAWN).is_none());
    }

    // RST-FR-MWAE: the text is trimmed, is not empty, and holds at most 8000
    // characters, counted as characters and not as bytes.
    #[test]
    fn the_text_is_trimmed_and_bounded() {
        assert_eq!(checked_text("  Use the cache.\n").unwrap(), "Use the cache.");
        assert_eq!(checked_text(" \n\t ").unwrap_err(), ERR_TEXT_EMPTY);
        assert!(checked_text(&"ä".repeat(STEERING_TEXT_LIMIT)).is_ok());
        assert_eq!(
            checked_text(&"a".repeat(STEERING_TEXT_LIMIT + 1)).unwrap_err(),
            ERR_TEXT_TOO_LONG
        );
        let padded = format!("  {}  ", "a".repeat(STEERING_TEXT_LIMIT));
        assert!(checked_text(&padded).is_ok(), "the limit counts the trimmed text");
    }

    // RST-FR-NUZP: the event payload names the run, the entry, and the state,
    // in the camelCase of the application's events, and holds no text.
    #[test]
    fn the_event_payload_holds_no_text() {
        let payload = SteeringChangedPayload {
            run_id: "r1".into(),
            steering_id: "s1".into(),
            state: STATE_DELIVERED.into(),
        };
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "runId": "r1", "steeringId": "s1", "state": "delivered" })
        );
    }
}
