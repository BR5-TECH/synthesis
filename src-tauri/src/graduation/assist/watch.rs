//! The watch of the waiting runs (`AWK-assisted-work.md` AWK-FR-QZLN to
//! AWK-FR-HGPA). It rides on the pull request read of
//! `GPP-github-polling.md`, so it has no timer, and no agent takes part.

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::super::pull_request_end::gateway::{self, Site};
use super::super::pull_request_end::refusals::{self, Read};
use super::super::*;
use super::{attempt, triggers};
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;
use crate::project_settings::assisted_work::AssistSettings;

/// One watch at a time, so two reads never start two attempts.
static WATCH: Mutex<()> = Mutex::new(());

/// Read the pull request of each watched run, and act on what it shows. Answers
/// the runs whose pull request was read now and is open (FMR-FR-PLFL).
pub(crate) fn watch<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Vec<String> {
    let mut read = Vec::new();
    let _one = WATCH.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(queue) = queue::project_queue(app) else {
        return read;
    };
    for run in &queue.runs {
        settle_left_over(app, run);
    }
    // Read again: the runs above moved.
    let Some(queue) = queue::project_queue(app) else {
        return read;
    };
    // AWK-FR-TVWE: the watched runs of each stream, in the run order.
    let mut streams: BTreeMap<&str, Vec<&GraduationRun>> = BTreeMap::new();
    for run in queue.runs.iter().filter(|run| is_watched(run)) {
        streams.entry(run.stream_id.as_str()).or_default().push(run);
    }
    for (stream_id, runs) in streams {
        match watch_stream(app, stream_id, &runs) {
            Ok(true) => read.extend(runs.iter().map(|run| run.id.clone())),
            Ok(false) => {}
            // RPR-FR-LAWK: GitHub limits the token or refuses it.
            Err(reason) if refusals::stops_the_rest(&reason) => return read,
            Err(_) => {}
        }
    }
    read
}

/// AWK-FR-TVWE: a run whose pull request reads `open`, and that waits or works
/// on an attempt.
fn is_watched(run: &GraduationRun) -> bool {
    run.pull_request.as_ref().is_some_and(|held| held.state == PullRequestState::Open)
        && (run.state == GraduationRunState::Waiting || run.attempt().is_some())
}

/// Bring a run that an earlier process or an earlier build left to its state.
fn settle_left_over<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) {
    let looping =
        app.try_project_store::<GraduationState>().is_some_and(|state| state.is_looping(&run.id));
    if run.attempt().is_some_and(|a| a.ending.is_some()) && !looping {
        attempt::settle_ended(app, &run.id);
        return;
    }
    if !pull_request_end::applies(run) {
        return;
    }
    let open = run.pull_request.as_ref().is_some_and(|held| held.state == PullRequestState::Open);
    let stream_stands = crate::streams::stream_by_id(app, &run.stream_id).is_some();
    let next = match run.state {
        // RPR-FR-KWCA: a completed run with an open pull request waits.
        GraduationRunState::Completed if open && stream_stands => GraduationRunState::Waiting,
        GraduationRunState::Waiting if run.pull_request.is_none() => {
            if run.pr_note.is_none() && stream_stands {
                // The end did not finish, so it runs again (RPR-FR-SOHA).
                let _ = pull_request_end::run_end(app, &run.id);
                return;
            }
            GraduationRunState::Completed
        }
        _ => return,
    };
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    if let Ok(mut fresh) = runs::load_run(app, &run.id) {
        if let Err(reason) = transitions::transition(app, &mut fresh, next) {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "assisted work could not move a run",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            );
        }
    }
}

/// One read for the runs of one stream, which hold one pull request. The error
/// is the typed error of the read. Answers whether an open pull request was read.
fn watch_stream<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    runs: &[&GraduationRun],
) -> Result<bool, String> {
    let active = runs.iter().find(|run| run.attempt().is_some());
    // AWK-FR-TVWE: only the newest waiting run can start an attempt.
    let lead = runs.iter().rev().find(|run| run.state == GraduationRunState::Waiting);
    let Some(held) = active.or(lead).and_then(|run| run.pull_request.clone()) else {
        return Ok(false);
    };
    let Some(root) = app.open_project_state().and_then(|state| state.root()) else {
        return Ok(false);
    };
    let project_key = queue::project_key(app);
    if refusals::waits(&project_key, Read::Watch, held.number) {
        return Ok(false);
    }
    let site = Site { root, project_key };
    let gateway = gateway::resolve(app);
    let answer = match gateway.watch_read(app, &site, held.number) {
        Ok(answer) => answer,
        Err(reason) => {
            // AWK-FR-HGPA: the last answer stays, and nothing starts.
            refusals::note_failure(&site.project_key, Read::Watch, held.number, &reason);
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "assisted work could not read a pull request",
                log_fields! {
                    "stream_id" => stream_id.to_string(),
                    "number" => held.number,
                    "code" => crate::git::pull_requests::error_code(&reason).to_string(),
                },
            );
            return Err(reason);
        }
    };
    refusals::clear(&site.project_key, Read::Watch, held.number);
    let Some(state) = pull_request_end::state_of(&answer.state) else {
        return Ok(false);
    };
    if state != PullRequestState::Open {
        pull_request_end::apply_state(app, stream_id, &held, state);
        return Ok(false);
    }
    let settings = super::settings_of(app);
    let unavailable = gateway.assist_unavailable(app, &site).is_some();
    // AWK-FR-SAKY: a head that the application did not push ends the attempt.
    // The record is read again, because the attempt can have pushed meanwhile.
    let current = active.and_then(|run| runs::load_run(app, &run.id).ok());
    if let Some(run) = current.filter(|run| run.attempt().is_some()) {
        let head = answer.read.head_sha.as_str();
        let known = run.assist.as_ref().and_then(|a| a.known_head.as_deref());
        let started = run.attempt().map(|a| a.start_head.as_str());
        if known != Some(head) && started != Some(head) {
            let ended = attempt::end(
                app,
                &run.id,
                AssistActionKind::AuthorPushed,
                GraduationRunState::Waiting,
            );
            if let Err(reason) = ended {
                logging::log_warn(
                    app,
                    &BUFFER,
                    &[Domain::Backend],
                    "assisted work could not end an attempt",
                    log_fields! { "run_id" => run.id.clone(), "reason" => reason },
                );
            }
        }
    }
    for run in runs {
        record_read(app, &run.id, &answer.read, held.number, settings, unavailable);
    }
    if let Some(lead) = lead.filter(|_| active.is_none() && settings.enabled && !unavailable) {
        attempt::start_if_due(app, &lead.id, settings.attempts);
    }
    Ok(true)
}

/// AWK-FR-BVSO: write what the read shows to one run, where it changed.
fn record_read<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    read: &PullRequestRead,
    number: u64,
    settings: AssistSettings,
    unavailable: bool,
) {
    let written = super::patch(app, run_id, |run| {
        let before = run.assist.clone();
        let assist = run.assist.get_or_insert_default();
        // AWK-FR-CWKF: a new pull request starts the count at zero.
        if assist.pull_request_number != Some(number) {
            assist.pull_request_number = Some(number);
            assist.attempts_used = 0;
            assist.handled_keys.clear();
        }
        assist.read = Some(read.clone());
        assist.attempt_limit = settings.attempts;
        assist.mode = if assist.stopped {
            AssistMode::Stopped
        } else if !settings.enabled {
            AssistMode::Off
        } else if unavailable {
            AssistMode::Unavailable
        } else {
            AssistMode::On
        };
        let reason = triggers::wait_reason(run);
        run.assist.get_or_insert_default().wait_reason = Some(reason);
        run.assist != before
    });
    if let Err(reason) = written {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "assisted work could not write a read",
            log_fields! { "run_id" => run_id.to_string(), "reason" => reason },
        );
    }
}
