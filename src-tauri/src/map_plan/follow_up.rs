//! MPR-FR-IANE to MPR-FR-VNDV: the follow-up turn. When the author has decided
//! every row of a proposal and accepted at least one, the module gives the
//! agent that proposed one turn with the results, so that it can propose the
//! next step that depends on them, or say that the step is done.
//!
//! The request is one Synthesis comment in the discussion of the proposal
//! (MPR-FR-KDTQ) and one turn of
//! that agent, on the terms of the re-prepare request (MPR-FR-QIJF,
//! MPR-FR-LOUI). It runs inside the turn of a decision (MPR-FR-HKYH).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::errors::{announce, error, store_unavailable};
use super::model::{MapPlanError, MapPlanProposal, MapPlanRow, RowFields, RowState};
use super::recording::open_store;
use super::reprepare::{join, proposer, start_turn, TurnRequest};
use super::store;
use crate::comments::{Participant, Stamp};
use crate::delivery::github::ERR_CHANGED_ON_TRACKER;
use crate::factory::hld::TaskText;
use crate::factory::orchestrator::effects::LiveEffects;
use crate::factory::orchestrator::model::{FactoryItem, ItemStatus};
use crate::factory::orchestrator::ops_control::get_state_impl;
use crate::fs::RootFs;
use crate::logging::{Domain, BUFFER};

/// MPR-FR-BCKW: the proposals whose follow-up waits for a running turn of the
/// agent that proposed. Kept in memory only: a deferral ends with the session.
static DEFERRED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// MPR-FR-BOZN: the longest act of the author. A window that closes in the middle of
/// one never ends it.
const LONGEST_ACT: Duration = Duration::from_secs(10 * 60);

/// The acts that are open on one proposal. Two windows can each have one.
struct Hold {
    acts: usize,
    until: Instant,
}

/// MPR-FR-IZKL, MPR-FR-BOZN: the proposals whose act of the author needs more
/// calls. Kept in memory only.
static HELD: Mutex<Option<HashMap<String, Hold>>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<HashMap<String, Hold>>> {
    HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// MPR-FR-IZKL: an act of more than one call on the proposal starts.
pub fn hold(proposal_id: &str) {
    hold_at(proposal_id, Instant::now());
}

pub(super) fn hold_at(proposal_id: &str, now: Instant) {
    let mut held = held();
    let holds = held.get_or_insert_with(HashMap::new);
    holds.retain(|_, hold| hold.until > now);
    let hold = holds.entry(proposal_id.to_string()).or_insert(Hold { acts: 0, until: now });
    hold.acts += 1;
    hold.until = now + LONGEST_ACT;
}

/// MPR-FR-IZKL: the act ended, also where it stopped, so the follow-up is
/// checked now.
pub fn release<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
) {
    if let Some(holds) = held().as_mut() {
        if let Some(hold) = holds.get_mut(proposal_id) {
            hold.acts -= 1;
        }
        holds.retain(|_, hold| hold.acts > 0);
    }
    follow_up_of(app, discussion_id, proposal_id);
}

fn is_held(proposal_id: &str) -> bool {
    let now = Instant::now();
    held().as_ref().and_then(|holds| holds.get(proposal_id)).is_some_and(|hold| hold.until > now)
}

fn deferred() -> std::sync::MutexGuard<'static, Option<HashSet<String>>> {
    DEFERRED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A test sets this state to say whether a turn of the agent runs, without a
/// turn registry. The application never sets it.
#[cfg(test)]
pub struct TurnRunsSeam(pub std::sync::Arc<std::sync::atomic::AtomicBool>);

/// MPR-FR-BCKW: whether a turn of the agent `handle` runs in the discussion.
fn turn_runs<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    handle: &str,
) -> bool {
    #[cfg(test)]
    if let Some(seam) = tauri::Manager::try_state::<TurnRunsSeam>(app) {
        return seam.0.load(std::sync::atomic::Ordering::SeqCst);
    }
    crate::agent_conversations::agent_turn_runs(app, discussion_id, handle)
}

/// MPR-FR-IANE: whether the proposal wants its follow-up now. No row waits, a
/// row is accepted, no row failed with `changed_on_tracker` or with a
/// retryable error (MPR-FR-MKZB), and the proposal
/// records no re-prepare request and no follow-up request.
pub fn wants_follow_up(proposal: &MapPlanProposal) -> bool {
    let rows = &proposal.rows;
    proposal.reprepare_requested_at.is_none()
        && proposal.follow_up_requested_at.is_none()
        && !rows.iter().any(|r| r.state == RowState::Waiting)
        && rows.iter().any(|r| r.state == RowState::Accepted)
        && !rows.iter().any(|r| {
            r.state == RowState::Failed
                && r.error.as_ref().is_some_and(|e| e.code == ERR_CHANGED_ON_TRACKER)
        })
        && !rows.iter().any(super::rules::retryable_failure)
}

/// MPR-FR-LAAK: the name of one decided row in the comment. An accepted issue
/// row names its number and its URL, so the agent can name it as a parent.
fn subject(row: &MapPlanRow) -> String {
    let title = row.title().to_string();
    let result = row.result.as_ref();
    match (&row.fields, row.state) {
        (RowFields::NewTask(_), _) => format!("the new task \"{title}\""),
        // MPR-FR-HXPF.
        (RowFields::ModifyTask(fields), RowState::Accepted) => {
            format!("the task {} \"{title}\", which was updated", fields.task_id)
        }
        (RowFields::DropTask(fields), RowState::Accepted) => {
            format!("the task {} \"{title}\", which was archived", fields.task_id)
        }
        (RowFields::ModifyTask(fields), _) => {
            format!("the update of the task {} \"{title}\"", fields.task_id)
        }
        (RowFields::DropTask(fields), _) => {
            format!("the drop of the task {} \"{title}\"", fields.task_id)
        }
        (RowFields::CreateMilestone(_) | RowFields::ModifyMilestone(_), RowState::Accepted) => {
            let number = result.and_then(|r| r.milestone_number.clone());
            let url = result.and_then(|r| r.milestone_url.clone());
            match (number, url) {
                (Some(n), Some(url)) => format!("milestone {n} \"{title}\" ({url})"),
                (Some(n), None) => format!("milestone {n} \"{title}\""),
                _ => format!("the milestone \"{title}\""),
            }
        }
        (_, RowState::Accepted) => {
            let number = result.and_then(|r| r.issue_number.clone());
            let url = result.and_then(|r| r.issue_url.clone());
            match (number, url) {
                (Some(n), Some(url)) => format!("#{n} \"{title}\" ({url})"),
                (Some(n), None) => format!("#{n} \"{title}\""),
                _ => format!("\"{title}\""),
            }
        }
        (RowFields::ModifyIssue(fields), _) => format!("#{} \"{title}\"", fields.number),
        (RowFields::CreateIssue(_), _) => format!("the new issue \"{title}\""),
        (RowFields::CreateMilestone(_), _) => format!("the new milestone \"{title}\""),
        (RowFields::ModifyMilestone(fields), _) => {
            format!("milestone {} \"{title}\"", fields.number)
        }
    }
}

/// MPR-FR-LAAK: the text of the follow-up. It names each accepted, rejected,
/// and failed row, and it asks the agent, by its handle, to propose the next
/// step or to say that the step is done. MPR-FR-YKRL: `stands` says what is
/// true now of the task of an accepted row.
pub fn follow_up_body(
    proposal: &MapPlanProposal,
    handle: &str,
    stands: &dyn Fn(&str) -> Option<&'static str>,
) -> String {
    let named = |state: RowState| -> Vec<String> {
        proposal.rows.iter().filter(|r| r.state == state).map(subject).collect()
    };
    let failed: Vec<String> = proposal
        .rows
        .iter()
        .filter(|r| r.state == RowState::Failed)
        .map(|r| {
            let code = r.error.as_ref().map_or("failed", |e| e.code.as_str());
            format!("{} ({code})", subject(r))
        })
        .collect();
    let mut sentences = vec![crate::conversation::answering::FOLLOW_UP_LEAD.to_string()];
    // MPR-FR-LAAK: a row that the author edited, and a row that had no effect.
    let edited: Vec<String> = proposal
        .rows
        .iter()
        .filter_map(|r| {
            let names = r.result.as_ref()?.edited_fields.as_ref()?;
            (r.state == RowState::Accepted)
                .then(|| format!("{} (fields: {})", subject(r), names.join(", ")))
        })
        .collect();
    let no_effect: Vec<String> = proposal
        .rows
        .iter()
        .filter(|r| {
            r.state == RowState::Accepted
                && r.result
                    .as_ref()
                    .and_then(|x| x.applied_changes.as_ref())
                    .is_some_and(Vec::is_empty)
        })
        .map(subject)
        .collect();
    for (label, rows) in [
        ("Accepted", named(RowState::Accepted)),
        ("Accepted with author edits", edited),
        ("Accepted with no effect, nothing was changed", no_effect),
        ("Rejected", named(RowState::Rejected)),
        ("Failed", failed),
    ] {
        if !rows.is_empty() {
            sentences.push(format!("{label}: {}.", join(&rows)));
        }
    }
    // MPR-FR-YKRL.
    for row in proposal.rows.iter().filter(|r| r.state == RowState::Accepted) {
        let task = row.result.as_ref().and_then(|r| r.task_id.as_deref());
        if let Some(words) = task.and_then(stands) {
            sentences.push(format!("The task \"{}\" {words}.", row.title()));
        }
    }
    sentences.push(format!(
        "@{handle}, propose the next step that depends on these, or say in one or two sentences that this step is done. You do not have to propose. Do not propose or show again what already waits for the author."
    ));
    sentences.join(" ")
}

/// MPR-FR-YKRL: what is true of a task in the Factory, in words about it.
fn stand_of(status: Option<ItemStatus>) -> &'static str {
    use ItemStatus as S;
    match status {
        None => "is not in the plan",
        Some(S::Running | S::AwaitingAuthor) => "is approved, and an agent works on it now",
        Some(S::AwaitingMerge) => "is done and waits for its merge",
        Some(S::Merged) => "is merged",
        Some(S::Failed) => "is approved, and its run failed",
        Some(S::Dropped) => "is dropped",
        Some(S::NotApproved | S::NoTaskText) => "is in the plan and not approved",
        Some(S::Shelved | S::Waiting | S::Ready | S::Held) => {
            "is in the plan and approved, and has not started"
        }
    }
}

/// MPR-FR-YKRL: the status of each task that is an item now, by its id. A state
/// that cannot be read says nothing.
fn task_stands<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal: &MapPlanProposal,
) -> Option<HashMap<String, ItemStatus>> {
    let makes_task =
        |r: &MapPlanRow| r.result.as_ref().is_some_and(|result| result.task_id.is_some());
    if !proposal.rows.iter().any(makes_task) {
        return None;
    }
    let state = get_state_impl(app, &BUFFER, &LiveEffects).ok()?;
    let task = |item: &FactoryItem| match &item.task_text {
        Some(TaskText::Task { task_id }) => Some((task_id.clone(), item.status)),
        _ => None,
    };
    Some(state.items.iter().filter_map(task).collect())
}

/// The counts of accepted, rejected, and failed rows, for the log record.
fn counts(proposal: &MapPlanProposal) -> (usize, usize, usize) {
    let count = |state: RowState| proposal.rows.iter().filter(|r| r.state == state).count();
    (count(RowState::Accepted), count(RowState::Rejected), count(RowState::Failed))
}

/// MPR-FR-VNDV: one record of the follow-up, with its outcome and the counts
/// of the rows. No record carries a title, a body, or a URL.
fn log_follow_up<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    proposal: &MapPlanProposal,
    outcome: &str,
    code: &str,
) {
    let (accepted, rejected, failed) = counts(proposal);
    let fields = crate::log_fields! {
        "operation" => "follow_up",
        "outcome" => outcome,
        "accepted" => accepted,
        "rejected" => rejected,
        "failed" => failed,
        "error" => code,
    };
    if outcome == "failed" {
        crate::logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "map plan follow-up failed",
            fields,
        );
    } else {
        crate::logging::log_info(app, &BUFFER, &[Domain::Backend], "map plan follow-up", fields);
    }
}

/// MPR-FR-LAAK, MPR-FR-LDJH, MPR-FR-LOUI: make the request. It appends the
/// Synthesis comment, dispatches one turn of the agent that proposed with the
/// comment as its trigger, and then records `follow_up_requested_at`. Where
/// the comment cannot be appended or the turn cannot be dispatched, it records
/// nothing. A comment that was appended stays in the log.
fn request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &RootFs,
    proposal: &mut MapPlanProposal,
    handle: String,
) -> Result<(), MapPlanError> {
    let comment_id = crate::notes::new_note_id();
    let now = crate::notes::now_rfc3339();
    let stands = task_stands(app, proposal);
    let words = |id: &str| stands.as_ref().map(|all| stand_of(all.get(id).copied()));
    // MPR-FR-KDTQ: the comment goes to the discussion of the proposal.
    // AGC-FR-YBJC: the comment of no turn, so it carries no tool list.
    let appended = crate::comments::append_agent_answer_with(
        store,
        super::owner::log_of(proposal.owner.as_ref()),
        &proposal.discussion_id,
        comment_id.clone(),
        crate::comments::AnswerContent {
            body: follow_up_body(proposal, &handle, &words),
            attachments: Vec::new(),
            tool_calls: Vec::new(),
        },
        Stamp { by: &Participant::synthesis(), at: &now },
    )
    .map_err(|reason| match reason.as_str() {
        crate::comments::ERR_DISCUSSION_RESOLVED => {
            error(crate::comments::ERR_DISCUSSION_RESOLVED, "The discussion is resolved.")
        }
        _ => store_unavailable(),
    })?;
    crate::comments::emit_discussion_changed(app, &appended);
    let turn = TurnRequest {
        discussion_id: proposal.discussion_id.clone(),
        target: super::owner::target_of(proposal.owner.as_ref()),
        nickname: handle,
        trigger_comment_id: comment_id,
    };
    start_turn(app, store, proposal, &turn)?;
    proposal.follow_up_requested_at = Some(now);
    if let Err(e) = store::write(store, proposal) {
        proposal.follow_up_requested_at = None;
        return Err(e);
    }
    announce(app, &proposal.discussion_id);
    Ok(())
}

/// MPR-FR-IANE, MPR-FR-BCKW: the follow-up of `proposal` where it wants one.
/// A running turn of the agent that proposed defers it. A failure is logged,
/// and the proposal stays as the decision left it.
fn request_if_wanted<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &RootFs,
    proposal: &mut MapPlanProposal,
) {
    // MPR-FR-IZKL: the release of the act checks it again.
    if !wants_follow_up(proposal) {
        return;
    }
    if is_held(&proposal.id) {
        // MPR-FR-BOZN: an act that never ends leaves it to a later turn.
        deferred().get_or_insert_with(HashSet::new).insert(proposal.id.clone());
        return;
    }
    let handle = match proposer(store, proposal) {
        Ok(handle) => handle,
        Err(e) => {
            // A proposal with no agent never gets a follow-up, so it is not
            // checked again at the next turn end.
            if let Some(set) = deferred().as_mut() {
                set.remove(&proposal.id);
            }
            return log_follow_up(app, proposal, "failed", &e.code);
        }
    };
    if turn_runs(app, &proposal.discussion_id, &handle) {
        deferred().get_or_insert_with(HashSet::new).insert(proposal.id.clone());
        return log_follow_up(app, proposal, "deferred", "");
    }
    if let Some(set) = deferred().as_mut() {
        set.remove(&proposal.id);
    }
    match request(app, store, proposal, handle) {
        Ok(()) => log_follow_up(app, proposal, "requested", ""),
        Err(e) => log_follow_up(app, proposal, "failed", &e.code),
    }
}

/// MPR-FR-IANE: the follow-up that a decision of the author asks for.
pub(super) fn request_after_decision<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    store: &RootFs,
    proposal: &mut MapPlanProposal,
) {
    request_if_wanted(app, store, proposal);
}

/// MPR-FR-GOKE: the follow-up of a proposal whose rows a Go accepted, where the
/// agent does not answer the Go.
pub fn follow_up_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    discussion_id: &str,
    proposal_id: &str,
) {
    let Ok(store) = open_store(app) else { return };
    let _turn = super::deciding::lock_decisions();
    let found = store::find(&store, proposal_id).filter(|p| p.discussion_id == discussion_id);
    if let Some(mut proposal) = found {
        request_if_wanted(app, &store, &mut proposal);
    }
}

/// MPR-FR-BCKW: a turn of a discussion terminated. Each follow-up of the
/// discussion that a running turn deferred is checked again, under the turn of
/// a decision.
pub fn request_deferred<R: tauri::Runtime>(app: &tauri::AppHandle<R>, discussion_id: &str) {
    let waiting: Vec<String> =
        deferred().as_ref().map(|set| set.iter().cloned().collect()).unwrap_or_default();
    if waiting.is_empty() {
        return;
    }
    let Ok(store) = open_store(app) else { return };
    let _turn = super::deciding::lock_decisions();
    for id in waiting {
        let Some(mut proposal) = store::find(&store, &id) else {
            if let Some(set) = deferred().as_mut() {
                set.remove(&id);
            }
            continue;
        };
        if proposal.discussion_id != discussion_id {
            continue;
        }
        if !wants_follow_up(&proposal) {
            if let Some(set) = deferred().as_mut() {
                set.remove(&id);
            }
            continue;
        }
        request_if_wanted(app, &store, &mut proposal);
    }
}

/// Empty the deferrals, for a test that must not see those of another.
#[cfg(test)]
pub fn reset_deferred_for_test() {
    *deferred() = None;
    *held() = None;
}
