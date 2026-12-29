//! MNT-FR-GIMW, MNT-FR-LRLD: how a run went on after a message or a restart, and the
//! observation of it in the memory of the agent.

use tauri::{AppHandle, Runtime};

use crate::agent_memory::model::{Basis, BasisKind, Draft, Kind, Scope};
use crate::logging::{log_warn, Domain, BUFFER};
use crate::statistics::time::parse_instant_ms;

use super::model::{ActionCause, ActionKind, ActionOutcome, ActionResult, MaintainerAction};
use super::model::{ResultKind, SignalKind};
use super::signals::Facts;

/// MNT-FR-GIMW: from when a stop is a stop after the action, and from when a run that
/// did not stop went on.
const STOPPED_MS: i64 = 10 * 60_000;
const WENT_ON_MS: i64 = 60 * 60_000;
/// An older action with no result gets none: its run is long past.
const FORGOTTEN_MS: i64 = 7 * 24 * 60 * 60_000;
/// The longest part of what the agent told a run, in an observation.
const TOLD_CHARS: usize = 400;

fn age_ms(action: &MaintainerAction, now: &str) -> Option<i64> {
    Some(parse_instant_ms(now)? - parse_instant_ms(&action.at)?)
}

/// Whether the result of an action is still to come.
pub(super) fn waits(action: &MaintainerAction, now: &str) -> bool {
    matches!(action.kind, ActionKind::Message | ActionKind::Restart)
        && action.outcome == ActionOutcome::Done
        && action.result.is_none()
        && age_ms(action, now).is_some_and(|age| age < FORGOTTEN_MS)
}

fn result_of(action: &MaintainerAction, facts: &Facts, age: i64) -> Option<ResultKind> {
    if action.item_id.as_ref().is_some_and(|id| facts.merged.contains(id)) {
        return Some(ResultKind::Merged);
    }
    let run = facts.runs.iter().find(|run| Some(&run.run_id) == action.run_id.as_ref());
    match run {
        Some(run) if run.stopped.is_some() => {
            (age >= STOPPED_MS).then_some(ResultKind::StoppedAgain)
        }
        // Its work is done, and only the merge is left.
        Some(run) if matches!(run.state.as_str(), "completed" | "waiting") => {
            Some(ResultKind::WentOn)
        }
        Some(run) if run.open => (age >= WENT_ON_MS).then_some(ResultKind::WentOn),
        // The run is discarded, or a new run of the item took its place.
        _ => (age >= STOPPED_MS).then_some(ResultKind::Ended),
    }
}

/// MNT-FR-GIMW: give each action that waits its result, where it is known now. Answers
/// those actions.
pub(super) fn settle(
    actions: &mut [MaintainerAction],
    facts: &Facts,
    now: &str,
) -> Vec<MaintainerAction> {
    let mut settled = Vec::new();
    for action in actions.iter_mut().filter(|a| waits(a, now)) {
        let Some(age) = age_ms(action, now) else { continue };
        if let Some(kind) = result_of(action, facts, age) {
            action.result = Some(ActionResult { kind, at: now.to_string() });
            settled.push(action.clone());
        }
    }
    settled
}

/// The words of the kind of a signal, from its key.
fn signal_words(key: &str) -> &'static str {
    let kind = match key.split(':').next().unwrap_or_default() {
        "stall" => SignalKind::NoProgress,
        "fail" => SignalKind::RepeatedFailure,
        "review" => SignalKind::ReviewNotConverging,
        "spend" => SignalKind::HighSpend,
        "stopped" => SignalKind::RunStopped,
        "cause" => SignalKind::SameCause,
        _ => return "something else happened",
    };
    match kind {
        SignalKind::NoProgress => "the run made no step for a long time",
        SignalKind::RepeatedFailure => "one command failed again and again",
        SignalKind::ReviewNotConverging => "the reviews asked for changes again and again",
        SignalKind::HighSpend => "the run used many tokens",
        SignalKind::SameCause => "more runs stopped for one cause",
        _ => "the run stopped",
    }
}

/// MEM-FR-POCI: the observation of an action with its result.
pub fn observation(action: &MaintainerAction) -> Option<Draft> {
    let (result, item) = (action.result.as_ref()?, action.item_id.as_deref()?);
    let (title, did) = match action.kind {
        ActionKind::Restart => ("A restart of the turn of", "restarted the turn and told it"),
        _ => ("A message to the run of", "wrote to the run"),
    };
    let after = match result.kind {
        ResultKind::Merged => "The work merged later.",
        ResultKind::StoppedAgain => "The run stopped again, so it did not help.",
        ResultKind::WentOn => "The run went on and did not stop again.",
        ResultKind::Ended => "The run ended with no result.",
    };
    let mut why: Vec<&str> = action.signals.iter().map(|key| signal_words(key)).collect();
    why.dedup();
    let why = match action.cause {
        ActionCause::Event if !why.is_empty() => why.join(", and "),
        _ => "the author asked for it".to_string(),
    };
    let told = action.reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let told: String = told.chars().take(TOLD_CHARS).collect();
    Some(Draft {
        kind: Kind::Observation,
        title: format!("{title} {item}").chars().take(120).collect(),
        body: format!("Why: {why}. You {did}: \"{told}\". {after}"),
        sources: Vec::new(),
        expires_at: None,
        tags: Vec::new(),
        check_at: None,
    })
}

/// MNT-FR-LRLD. An action of an external agent is none of the agent with the memory.
pub(super) fn remember<R: Runtime>(app: &AppHandle<R>, settled: &[MaintainerAction]) {
    if !crate::agent_memory::is_on(app) {
        return;
    }
    let Some(roots) = crate::conversation::notices::roots_of(app) else { return };
    let Ok(owner) = crate::agent_memory::default_identity(app) else { return };
    let memory = crate::agent_memory::memory_of(app, &owner, Some(&roots));
    for action in settled.iter().filter(|a| a.cause != ActionCause::External) {
        let Some(draft) = observation(action) else { continue };
        let basis =
            Basis { kind: BasisKind::Outcome, reference: action.id.clone(), words: String::new() };
        match memory.observe(draft, basis) {
            Ok(_) => crate::agent_memory::commands::emit_changed(app, &owner, Scope::Project, None),
            Err(error) => log_warn(
                app,
                &BUFFER,
                &[Domain::Ai, Domain::Backend],
                "the result of an action could not be remembered",
                crate::log_fields! { "code" => error.code(), "reason" => error.reason() },
            ),
        }
    }
}
