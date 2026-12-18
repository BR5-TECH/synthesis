//! Run steering (`RST-run-steering.md`): the run's steering log, the two
//! commands of the author, and the inbox the executor reads.
//!
//! The process holds the log of each run that was steered, as it holds the
//! live turn (`live_turn.rs`): the loop has its own copy of the run, and a
//! command has another. Every read and every write of a run takes the log
//! from here (`overlay`), so no copy loses an entry or brings back an old
//! state. The log is written durably with the run record (RST-FR-VYNG).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use tokio::sync::watch;

use super::live_turn::SteeringEntry;
use super::*;
use crate::project_scope::events::EmitToProject;
use crate::tools::agent_exec::{SteeringInbox, SteeringMessage, SteeringMode, SteeringWait};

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
    wake: watch::Sender<u64>,
}

impl RunLog {
    fn new(entries: Vec<SteeringEntry>) -> Self {
        RunLog { entries, wake: watch::channel(0).0 }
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
    run.steering = log.entries.clone();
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
    Some(Ok(entry.clone()))
}

/// RST-FR-TIYN, RST-FR-ZNEV, RST-FR-GFPS: the next `queued` entry to send:
/// the first `interrupt` entry in submission order, else, where `after_step`
/// is true, the first `after_step` entry.
fn next_queued(log: &RunLog, after_step: bool) -> Option<String> {
    let queued = |mode: SteeringMode| {
        log.entries.iter().find(|e| e.state == STATE_QUEUED && e.mode == mode.as_str())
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
    let live = run.live_turn.clone().ok_or_else(|| refuse(ERR_NO_LIVE_TURN))?;
    if !live.steerable {
        return Err(refuse(ERR_STEERING_UNSUPPORTED));
    }
    let entry = SteeringEntry {
        id: crate::notes::new_note_id(),
        text,
        mode: mode.as_str().to_string(),
        state: STATE_QUEUED.to_string(),
        turn_kind: live.turn_kind.clone(),
        pass: run.pass(),
        submitted_at: crate::notes::now_rfc3339_millis(),
        delivered_at: None,
    };
    {
        let mut held = logs();
        let log = log_of(&mut held, &run);
        log.entries.push(entry.clone());
        log.wake.send_modify(|count| *count += 1);
    }
    // RST-FR-VYNG: durable before the command returns.
    runs::save_run_logged(&app, &mut run, "steer")?;
    announce(&app, &run_id, &entry);
    log_command(&app, COMMAND, &run_id, (&entry.id, mode.as_str()), STATE_QUEUED);
    // The executor can take the entry at once, so the entry is read back.
    let current = run.steering.iter().find(|e| e.id == entry.id).cloned();
    Ok(current.unwrap_or(entry))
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
    let moved = {
        let mut held = logs();
        move_queued(log_of(&mut held, &run), &steering_id, STATE_WITHDRAWN)
    };
    let entry = match moved {
        None => return Err(refuse(ERR_STEERING_NOT_FOUND, "")),
        Some(Err(held)) => return Err(refuse(ERR_NOT_QUEUED, &held.mode)),
        Some(Ok(entry)) => entry,
    };
    runs::save_run_logged(&app, &mut run, "withdraw_steering")?;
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
        log.entries
            .iter_mut()
            .filter(|e| e.state == STATE_QUEUED)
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
    /// RST-FR-VYNG: write the run, so every reader gets the change. A run
    /// that cannot be read or written is logged; the turn goes on.
    fn persist(&self) {
        match runs::load_run_if_present(&self.app, &self.run_id) {
            Ok(Some(mut run)) => {
                let _ = runs::save_run_logged(&self.app, &mut run, "deliver_steering");
            }
            _ => logging::log_warn(
                &self.app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "graduation could not record a steering delivery",
                log_fields! { "run_id" => self.run_id.clone() },
            ),
        }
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
                let waits = logs().get(&run_id).is_some_and(|log| {
                    log.entries.iter().any(|e| {
                        e.state == STATE_QUEUED && e.mode == SteeringMode::Interrupt.as_str()
                    })
                });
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
        Some(SteeringMessage { id: entry.id, text: entry.text, mode })
    }
}

/// RST-FR-ADRQ: the delivered entries of the log, in delivery order, for the
/// structured input of a turn.
pub(crate) fn delivered_in_order(run: &GraduationRun) -> Vec<&SteeringEntry> {
    let mut delivered: Vec<&SteeringEntry> =
        run.steering.iter().filter(|e| e.state == STATE_DELIVERED).collect();
    delivered.sort_by(|a, b| a.delivered_at.cmp(&b.delivered_at));
    delivered
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, mode: &str, state: &str) -> SteeringEntry {
        SteeringEntry {
            id: id.into(),
            text: format!("text {id}"),
            mode: mode.into(),
            state: state.into(),
            turn_kind: "work".into(),
            pass: 1,
            submitted_at: "2026-12-18T10:00:00.000Z".into(),
            delivered_at: None,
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
