//! The agent notes and the follow-ups of a run (`RNF-run-notes-and-follow-ups.md`).
//!
//! The loop holds its own copy of a run while a turn runs, and a command or a
//! served tool changes the notes at the same time. So this process holds the
//! notes and the follow-ups of each run it has touched, as `steering` holds the
//! steering log, and every write of the run takes them from here (`overlay`).
//! No copy then drops a note or brings back an old state (RNF-FR-MGHE).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::*;

/// RNF-FR-SNBO: the note is not on the run.
pub const ERR_UNKNOWN_NOTE: &str = "unknown_note";
/// RNF-FR-QDWK: a task was made from the note already.
pub const ERR_NOTE_HAS_TASK: &str = "note_has_task";
/// RNF-FR-DWOT: the follow-up is not on the run.
pub const ERR_UNKNOWN_FOLLOW_UP: &str = "unknown_follow_up";
/// RNF-FR-DWOT: the follow-up is decided already.
pub const ERR_FOLLOW_UP_DECIDED: &str = "follow_up_decided";
/// RNF-FR-PXHC: the text is not the one that the author read.
pub const ERR_FOLLOW_UP_CHANGED: &str = "follow_up_changed";
/// RNF-FR-CZLT: the run belongs to no Factory item under a feature.
pub const ERR_NO_FEATURE: &str = "no_feature";
/// RNF-FR-SNBO, RNF-FR-DWOT: the run is not known.
pub const ERR_RUN_NOT_FOUND: &str = "run_not_found";

/// The notes and the follow-ups that this process holds for one run.
#[derive(Clone, Default)]
struct Held {
    notes: Vec<AgentNote>,
    follow_ups: Vec<FollowUp>,
}

static HELD: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn held() -> std::sync::MutexGuard<'static, HashMap<String, Held>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// RNF-FR-MGHE: give `run` the notes and the follow-ups that this process
/// holds for it. The entry stays for the life of the process, also for a run
/// that ended, because a read must never let go of a change that a command
/// has made and not yet written (RNF-FR-BTXR).
pub(super) fn overlay(run: &mut GraduationRun) {
    let map = held();
    let Some(entry) = map.get(&run.id) else { return };
    run.agent_notes = entry.notes.clone();
    run.follow_ups = entry.follow_ups.clone();
}

/// RNF-FR-DWOT, RNF-FR-QDWK: the entries that a command which creates a task
/// holds now, as `run:id`, so a second command of the same entry is refused
/// before it creates anything.
static DECIDING: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

/// Lets go of the claim of one decision when dropped.
pub(super) struct Claim(String);

impl Claim {
    pub(super) fn take(run_id: &str, entry_id: &str) -> Option<Claim> {
        let key = format!("{run_id}:{entry_id}");
        let mut deciding = DECIDING.lock().unwrap_or_else(|e| e.into_inner());
        // The claim is built only when the key is new: a claim that is dropped
        // here takes this lock again and lets go of the claim of another call.
        deciding.insert(key.clone()).then(|| Claim(key))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        DECIDING.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
    }
}

/// Change the entries of `run_id` under the hold of this process, seeded from
/// the stored record where the process holds none. The stored record is read
/// before the hold, because a read overlays and takes the hold itself.
fn change<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    op: &str,
    act: impl FnOnce(&mut Held) -> Result<T, String>,
) -> Result<T, String> {
    let stored = runs::load_run(app, run_id).map_err(|_| ERR_RUN_NOT_FOUND.to_string())?;
    let (answer, before) = {
        let mut map = held();
        let entry = map.entry(run_id.to_string()).or_insert_with(|| Held {
            notes: stored.agent_notes.clone(),
            follow_ups: stored.follow_ups.clone(),
        });
        let before = entry.clone();
        (act(entry)?, before)
    };
    // RNF-FR-MGHE / RNF-FR-OEPU: durable before the caller answers; the write
    // emits "graduation run changed". A write that fails takes the change back,
    // so the process holds nothing that the record does not.
    if let Err(error) = runs::save_live_fields(app, run_id, op) {
        held().insert(run_id.to_string(), before);
        return Err(error);
    }
    Ok(answer)
}

/// The next id of a list whose ids are `<prefix><n>` (RNF-FR-HNES).
fn next_id<'a>(prefix: &str, ids: impl Iterator<Item = &'a str>) -> String {
    let last = ids.filter_map(|id| id.strip_prefix(prefix)?.parse::<u64>().ok()).max();
    format!("{prefix}{}", last.unwrap_or(0) + 1)
}

/// RNF-FR-MJFJ: record one note of a run agent.
pub fn record_agent_note<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    level: AgentNoteLevel,
    text: String,
    turn_kind: &str,
    pass: u32,
) -> Result<AgentNote, String> {
    let note = change(app, run_id, "record_agent_note", |held| {
        let note = AgentNote {
            id: next_id("n", held.notes.iter().map(|n| n.id.as_str())),
            level,
            text,
            turn_kind: turn_kind.to_string(),
            pass,
            at: crate::notes::now_rfc3339(),
            state: AgentNoteState::New,
            acknowledged_at: None,
            task_id: None,
            task_feature_id: None,
        };
        held.notes.push(note.clone());
        Ok(note)
    });
    log_entry(app, run_id, note.as_ref().map(|n| n.id.as_str()), "note", level.as_str(), &note);
    note
}

/// The arguments of one follow-up (PFU-FR-LYAB), already checked.
pub struct FollowUpInput {
    pub kind: FollowUpKind,
    pub title: String,
    pub description: String,
    pub reason: String,
}

/// RNF-FR-MJFJ: record one follow-up of a run agent.
pub fn record_follow_up<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    input: FollowUpInput,
    turn_kind: &str,
    pass: u32,
) -> Result<FollowUp, String> {
    let kind = input.kind;
    let follow_up = change(app, run_id, "record_follow_up", |held| {
        let follow_up = FollowUp {
            id: next_id("f", held.follow_ups.iter().map(|f| f.id.as_str())),
            kind: input.kind,
            title: input.title,
            description: input.description,
            revision: 0,
            reason: input.reason,
            turn_kind: turn_kind.to_string(),
            pass,
            at: crate::notes::now_rfc3339(),
            state: FollowUpState::Proposed,
            decided_at: None,
            task_id: None,
            task_feature_id: None,
        };
        held.follow_ups.push(follow_up.clone());
        Ok(follow_up)
    });
    let id = follow_up.as_ref().map(|f| f.id.as_str());
    log_entry(app, run_id, id, "follow_up", kind.as_str(), &follow_up);
    follow_up
}

/// RNF-FR-ZODV, NAT-FR-RIGL, PFU-FR-DLHJ: the record of an appended note or
/// follow-up, with the tool that made it; no text.
fn log_entry<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    id: Result<&str, &String>,
    what: &str,
    kind: &str,
    outcome: &Result<T, String>,
) {
    let fields = log_fields! {
        "run_id" => run_id,
        "id" => id.ok().unwrap_or_default(),
        "entry" => what,
        "tool" => if what == "note" { "notify_author" } else { "propose_follow_up" },
        "kind" => kind,
        "outcome" => match outcome { Ok(_) => "recorded", Err(error) => error.as_str() },
    };
    if outcome.is_ok() {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation recorded an agent entry",
            fields,
        );
    } else {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Ai, Domain::Backend],
            "graduation did not record an agent entry",
            fields,
        );
    }
}

/// RNF-FR-ZODV: the record of a command; no text.
pub(super) fn log_command<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    operation: &str,
    run_id: &str,
    id: &str,
    outcome: &str,
) {
    let fields = log_fields! { "run_id" => run_id, "id" => id, "operation" => operation, "outcome" => outcome };
    if outcome == "done" {
        logging::log_info(app, &BUFFER, &[Domain::Backend], "graduation run entry decided", fields);
    } else {
        logging::log_warn(app, &BUFFER, &[Domain::Backend], "graduation run entry refused", fields);
    }
}

/// RNF-FR-SNBO: acknowledge one note.
pub(super) fn acknowledge_note_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    note_id: &str,
) -> Result<GraduationRun, String> {
    let done = change(app, run_id, "acknowledge_agent_note", |held| {
        let note = held
            .notes
            .iter_mut()
            .find(|n| n.id == note_id)
            .ok_or_else(|| ERR_UNKNOWN_NOTE.to_string())?;
        if note.state == AgentNoteState::New {
            note.state = AgentNoteState::Acknowledged;
            note.acknowledged_at = Some(crate::notes::now_rfc3339());
        }
        Ok(())
    });
    let outcome = done.as_ref().err().map(String::as_str).unwrap_or("done");
    log_command(app, "acknowledge_agent_note", run_id, note_id, outcome);
    done?;
    runs::load_run(app, run_id)
}

/// The task that a command made, for the entry that records it (RNF-FR-OBWT,
/// RNF-FR-GWOJ, RNF-FR-YTJE).
pub struct Accepted {
    pub task_id: String,
    pub task_feature_id: Option<String>,
}

/// RNF-FR-LKPZ: the count of characters of the task name of a note.
const NOTE_TASK_NAME_CHARS: usize = 80;

/// RNF-FR-LKPZ: the name of the task of a note, from its first line with
/// text. A long line is cut between two words where it can be.
pub(super) fn note_task_name(text: &str) -> &str {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let Some((limit, _)) = line.char_indices().nth(NOTE_TASK_NAME_CHARS) else {
        return crate::tasks::cut_name(line);
    };
    let end = line[..limit].rfind(char::is_whitespace).unwrap_or(limit);
    crate::tasks::cut_name(&line[..end])
}

/// RNF-FR-QDWK, RNF-FR-YTJE: make one task from a note. `create` makes the
/// task and records its feature, and `discard` takes the task back where the
/// note could not record it.
pub(super) fn create_note_task_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    note_id: &str,
    create: impl FnOnce(&AgentNote) -> Result<Accepted, String>,
    discard: impl FnOnce(&Accepted),
) -> Result<GraduationRun, String> {
    const OPERATION: &str = "create_note_task";
    let Some(_claim) = Claim::take(run_id, note_id) else {
        log_command(app, OPERATION, run_id, note_id, ERR_NOTE_HAS_TASK);
        return Err(ERR_NOTE_HAS_TASK.to_string());
    };
    // The note is checked before anything is created, so a refusal creates no
    // task.
    let pending =
        runs::load_run(app, run_id).map_err(|_| ERR_RUN_NOT_FOUND.to_string()).and_then(|run| {
            match run.agent_notes.into_iter().find(|n| n.id == note_id) {
                None => Err(ERR_UNKNOWN_NOTE.to_string()),
                Some(n) if n.task_id.is_some() => Err(ERR_NOTE_HAS_TASK.to_string()),
                Some(n) => Ok(n),
            }
        });
    let note = pending.inspect_err(|error| log_command(app, OPERATION, run_id, note_id, error))?;
    let made = create(&note)
        .inspect_err(|_| log_command(app, OPERATION, run_id, note_id, "task_not_created"))?;
    let done = change(app, run_id, OPERATION, |held| {
        let entry = held
            .notes
            .iter_mut()
            .find(|n| n.id == note_id)
            .ok_or_else(|| ERR_UNKNOWN_NOTE.to_string())?;
        if entry.state == AgentNoteState::New {
            entry.state = AgentNoteState::Acknowledged;
            entry.acknowledged_at = Some(crate::notes::now_rfc3339());
        }
        entry.task_id = Some(made.task_id.clone());
        entry.task_feature_id = made.task_feature_id.clone();
        Ok(())
    });
    let outcome = done.as_ref().err().map(String::as_str).unwrap_or("done");
    log_command(app, OPERATION, run_id, note_id, outcome);
    if done.is_err() {
        // RNF-FR-ALUP: a task that the note does not record is taken back.
        discard(&made);
    }
    done?;
    runs::load_run(app, run_id)
}

/// RNF-FR-GWOJ: the feature of an accepted follow-up whose record failed before.
pub(super) fn keep_follow_up_feature<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    follow_up_id: &str,
    feature_id: &str,
) -> Result<(), String> {
    change(app, run_id, "decide_follow_up", |held| {
        if let Some(entry) = held.follow_ups.iter_mut().find(|f| f.id == follow_up_id) {
            entry.task_feature_id = Some(feature_id.to_string());
        }
        Ok(())
    })
}

/// RNF-FR-KEUO: give a follow-up that waits another title and another text. A
/// decision in flight holds the follow-up, so it never takes a text that nobody read.
pub(crate) fn revise_follow_up<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    follow_up_id: &str,
    title: String,
    description: String,
) -> Result<GraduationRun, String> {
    let done = (|| {
        let decided = || ERR_FOLLOW_UP_DECIDED.to_string();
        let _claim = Claim::take(run_id, follow_up_id).ok_or_else(decided)?;
        runs::load_run(app, run_id).map_err(|_| ERR_RUN_NOT_FOUND.to_string())?;
        change(app, run_id, "revise_follow_up", |held| {
            let entry = held
                .follow_ups
                .iter_mut()
                .find(|f| f.id == follow_up_id)
                .ok_or_else(|| ERR_UNKNOWN_FOLLOW_UP.to_string())?;
            if entry.state != FollowUpState::Proposed {
                return Err(decided());
            }
            entry.title = title;
            entry.description = description;
            entry.revision += 1;
            Ok(())
        })
    })();
    let outcome = done.as_ref().err().map(String::as_str).unwrap_or("done");
    log_command(app, "revise_follow_up", run_id, follow_up_id, outcome);
    done?;
    runs::load_run(app, run_id)
}

/// RNF-FR-DWOT, RNF-FR-WOXR, RNF-FR-OBWT: accept or dismiss one follow-up. An
/// accept calls `create` with the follow-up, which makes the task and records its
/// feature.
pub(super) fn decide_follow_up_impl<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    follow_up_id: &str,
    accept: bool,
    revision: Option<u32>,
    create: impl FnOnce(&FollowUp) -> Result<Accepted, String>,
    discard: impl FnOnce(&Accepted),
) -> Result<GraduationRun, String> {
    // One decision at a time for one follow-up, so two accepts never create
    // two tasks.
    let Some(_claim) = Claim::take(run_id, follow_up_id) else {
        log_command(app, "decide_follow_up", run_id, follow_up_id, ERR_FOLLOW_UP_DECIDED);
        return Err(ERR_FOLLOW_UP_DECIDED.to_string());
    };
    // The follow-up is checked before anything is created, so a refusal
    // creates no task.
    let pending = {
        let stored = runs::load_run(app, run_id).map_err(|_| ERR_RUN_NOT_FOUND.to_string());
        stored.and_then(|run| {
            let found = run.follow_ups.iter().find(|f| f.id == follow_up_id).cloned();
            match found {
                None => Err(ERR_UNKNOWN_FOLLOW_UP.to_string()),
                Some(f) if f.state != FollowUpState::Proposed => {
                    Err(ERR_FOLLOW_UP_DECIDED.to_string())
                }
                // RNF-FR-PXHC: the author decides on the text that shows.
                Some(f) if revision.is_some_and(|read| read != f.revision) => {
                    Err(ERR_FOLLOW_UP_CHANGED.to_string())
                }
                Some(f) => Ok(f),
            }
        })
    };
    let follow_up = match pending {
        Ok(follow_up) => follow_up,
        Err(error) => {
            log_command(app, "decide_follow_up", run_id, follow_up_id, &error);
            return Err(error);
        }
    };
    let accepted = match accept {
        false => None,
        true => match create(&follow_up) {
            Ok(accepted) => Some(accepted),
            Err(error) => {
                log_command(app, "decide_follow_up", run_id, follow_up_id, "task_not_created");
                return Err(error);
            }
        },
    };
    let done = change(app, run_id, "decide_follow_up", |held| {
        let entry = held
            .follow_ups
            .iter_mut()
            .find(|f| f.id == follow_up_id)
            .ok_or_else(|| ERR_UNKNOWN_FOLLOW_UP.to_string())?;
        if entry.state != FollowUpState::Proposed {
            return Err(ERR_FOLLOW_UP_DECIDED.to_string());
        }
        entry.decided_at = Some(crate::notes::now_rfc3339());
        match &accepted {
            None => entry.state = FollowUpState::Dismissed,
            Some(accepted) => {
                entry.state = FollowUpState::Accepted;
                entry.task_id = Some(accepted.task_id.clone());
                entry.task_feature_id = accepted.task_feature_id.clone();
            }
        }
        Ok(())
    });
    let outcome = done.as_ref().err().map(String::as_str).unwrap_or("done");
    log_command(app, "decide_follow_up", run_id, follow_up_id, outcome);
    if done.is_err() {
        // RNF-FR-ALUP: a decision that is not recorded leaves no task.
        if let Some(accepted) = &accepted {
            discard(accepted);
        }
    }
    done?;
    runs::load_run(app, run_id)
}
