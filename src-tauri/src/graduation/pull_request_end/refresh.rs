//! The state of a run's pull request (`RPR-run-pull-request.md` RPR-FR-ONCM,
//! RPR-FR-SRPD, RPR-FR-NQZY).
//!
//! A merged pull request removes the stream of the run. A closed one keeps it.
//! The background read rides on the poll of `GPP-github-polling.md` and on the
//! background refresh of `UFM-update-from-main.md` (UFM-FR-KWDJ). Both call
//! `refresh_open_pull_requests_in_background`. Where no window keeps the reads
//! recent, the timer of this module starts one (RPR-FR-ZGIX).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::super::*;
use super::gateway::{self, Site};
use super::records;
use super::refusals::{self, Read};
use crate::project::OpenProject as _;
use crate::project_scope::context::JoinLogged as _;

/// RPR-FR-ZGIX: the time between two looks of the timer.
const LOOK: Duration = Duration::from_secs(60);

/// RPR-FR-ZGIX: the age of the last read from which the timer starts one.
pub(in crate::graduation) const READ_AGE: Duration = Duration::from_secs(6 * 60);

/// The background reads, by project key. Each project has one at a time.
#[derive(Default)]
pub(in crate::graduation) struct Reads(HashMap<String, ProjectRead>);

struct ProjectRead {
    started: Instant,
    running: bool,
}

impl Reads {
    /// Take the read of the project, unless one runs.
    pub(in crate::graduation) fn begin(&mut self, project_key: &str, now: Instant) -> bool {
        if self.0.get(project_key).is_some_and(|read| read.running) {
            return false;
        }
        self.0.insert(project_key.to_string(), ProjectRead { started: now, running: true });
        true
    }

    pub(in crate::graduation) fn end(&mut self, project_key: &str) {
        if let Some(read) = self.0.get_mut(project_key) {
            read.running = false;
        }
    }

    /// RPR-FR-ZGIX: whether the timer starts a read of the project.
    pub(in crate::graduation) fn is_due(&self, project_key: &str, now: Instant) -> bool {
        self.0.get(project_key).is_none_or(|read| {
            !read.running && now.saturating_duration_since(read.started) >= READ_AGE
        })
    }
}

static READS: LazyLock<Mutex<Reads>> = LazyLock::new(Default::default);

pub(in crate::graduation) fn reads() -> std::sync::MutexGuard<'static, Reads> {
    READS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// RPR-FR-GXVM: held for the length of a read of every stream, so a read that
/// the author asked for waits for the one that runs.
static READ: Mutex<()> = Mutex::new(());

/// RPR-FR-AWLL: the state a GitHub answer names, or `None` for a word that is
/// no state of the three.
pub(crate) fn state_of(answer: &str) -> Option<PullRequestState> {
    match answer {
        "open" => Some(PullRequestState::Open),
        "merged" => Some(PullRequestState::Merged),
        "closed" => Some(PullRequestState::Closed),
        _ => None,
    }
}

/// The project's repository and the project key a read presents its token for.
pub(super) fn site_of<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
) -> Option<Site> {
    let root = app.open_project_state().and_then(|state| state.root())?;
    Some(Site { root, project_key: project_key.to_string() })
}

/// RPR-FR-ONCM: read the state of one pull request and record a change.
///
/// A read that fails keeps the last state and sets nothing else. `always`
/// writes the time of the read also where the state did not change, which a
/// read the author asked for does. The error is the typed error of the read.
pub(super) fn read_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    project_key: &str,
    stream_id: &str,
    held: &RunPullRequest,
    always: bool,
) -> Result<(), String> {
    let gateway = gateway::resolve(app);
    let site = site_of(app, project_key).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let detail = match gateway.pull_request(app, &site, held.number) {
        Ok(detail) => detail,
        Err(reason) => {
            refusals::note_failure(project_key, Read::State, held.number, &reason);
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "pull request state read failed",
                log_fields! {
                    "stream_id" => stream_id.to_string(),
                    "number" => held.number,
                    "code" => crate::git::pull_requests::error_code(&reason).to_string(),
                },
            );
            return Err(reason);
        }
    };
    refusals::clear(project_key, Read::State, held.number);
    let state = state_of(&detail.state).ok_or_else(|| "unknown_state".to_string())?;
    if state == held.state && !always {
        return Ok(());
    }
    let read =
        RunPullRequest { state, state_checked_at: crate::notes::now_rfc3339(), ..held.clone() };
    write_state(app, stream_id, &read);
    if state != held.state {
        logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "pull request state changed",
            log_fields! {
                "stream_id" => stream_id.to_string(),
                "number" => held.number,
                "from" => held.state.as_str().to_string(),
                "to" => state.as_str().to_string(),
            },
        );
    }
    if state == PullRequestState::Merged {
        remove_merged_stream(app, stream_id);
    }
    Ok(())
}

/// RPR-FR-KWCA: record a state that the watch read, and remove the stream of a
/// merged pull request (RPR-FR-SRPD).
pub(crate) fn apply_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    held: &RunPullRequest,
    state: PullRequestState,
) {
    let read =
        RunPullRequest { state, state_checked_at: crate::notes::now_rfc3339(), ..held.clone() };
    write_state(app, stream_id, &read);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "pull request state changed",
        log_fields! {
            "stream_id" => stream_id.to_string(),
            "number" => held.number,
            "from" => held.state.as_str().to_string(),
            "to" => state.as_str().to_string(),
        },
    );
    if state == PullRequestState::Merged {
        remove_merged_stream(app, stream_id);
    }
}

/// RPR-FR-AWLL, RPR-FR-LXUO: write a read state to every run of the stream that
/// holds the pull request, and to the stream record in the same step where the
/// record holds that pull request.
fn write_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
    read: &RunPullRequest,
) {
    for run in records::stream_runs(app, stream_id) {
        if run.pull_request.as_ref().is_none_or(|held| held.number != read.number) {
            continue;
        }
        let written = records::patch_run(app, &run.id, |run| {
            run.pull_request = Some(read.clone());
            true
        });
        match written {
            Ok(_) => records::settle_run_state(app, &run.id),
            Err(reason) => logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "pull request state could not be written to a run",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason },
            ),
        }
    }
    let on_stream = crate::streams::stream_by_id(app, stream_id)
        .and_then(|stream| stream.pull_request)
        .is_some_and(|held| held.number == read.number);
    if on_stream {
        if let Err(reason) =
            crate::streams::record_stream_pull_request(app, stream_id, Some(read.clone()))
        {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "pull request state could not be written to a stream",
                log_fields! { "stream_id" => stream_id.to_string(), "reason" => reason },
            );
        }
    }
}

/// RPR-FR-LQTB: a run of the stream that has not ended, or a completed one whose
/// own pull request does not read `merged`: its end can still be at work, or can
/// have failed before the push. The runs that have not ended are read first, so
/// a run that completes during this read is found by one of the two.
fn run_after_merge<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    stream_id: &str,
) -> Option<String> {
    let working = queue::project_queue(app).and_then(|queue| {
        queue.runs.into_iter().find(|run| run.stream_id == stream_id && !run.state.is_terminal())
    });
    if let Some(run) = working {
        return Some(run.id);
    }
    records::stream_runs(app, stream_id)
        .into_iter()
        .find(|run| {
            // A loop that still stands in an ended attempt writes the stream.
            run.attempt().is_some()
                || run
                    .pull_request
                    .as_ref()
                    .is_none_or(|held| held.state != PullRequestState::Merged)
        })
        .map(|run| run.id)
}

/// RPR-FR-SRPD: remove the stream of a merged pull request, with no check of
/// unmerged commits. A refusal is logged, and the removal tries again at the
/// next read.
pub(super) fn remove_merged_stream<R: tauri::Runtime>(app: &tauri::AppHandle<R>, stream_id: &str) {
    if let Some(run_id) = run_after_merge(app, stream_id) {
        logging::log_debug(
            app,
            &BUFFER,
            &[Domain::Backend],
            "stream kept after its pull request merged: a later run is not merged",
            log_fields! { "stream_id" => stream_id.to_string(), "run_id" => run_id },
        );
        return;
    }
    match crate::streams::delete_stream_now(app, stream_id, false, false) {
        Ok(()) => logging::log_info(
            app,
            &BUFFER,
            &[Domain::Backend],
            "stream removed after its pull request merged",
            log_fields! { "stream_id" => stream_id.to_string() },
        ),
        Err(reason) => logging::log_debug(
            app,
            &BUFFER,
            &[Domain::Backend],
            "stream kept after its pull request merged",
            log_fields! {
                "stream_id" => stream_id.to_string(),
                "code" => crate::git::pull_requests::error_code(&reason).to_string(),
            },
        ),
    }
}

/// What one read of the streams found.
#[derive(Default)]
struct StreamsRead {
    /// The pull requests whose state was not read.
    unread: u32,
    /// RPR-FR-LAWK: GitHub limits the token or refuses it, so nothing more is
    /// sent.
    stopped: bool,
}

/// RPR-FR-ONCM, RPR-FR-SRPD: read each open pull request of the project's
/// streams, and try again the removal of each stream whose pull request merged
/// and which a refusal kept.
fn read_streams<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> StreamsRead {
    let key = queue::project_key(app);
    let mut read = StreamsRead::default();
    for stream in crate::streams::live_streams(app) {
        let Some(held) = stream.pull_request.as_ref() else {
            continue;
        };
        match held.state {
            PullRequestState::Open => {
                if read.stopped || refusals::waits(&key, Read::State, held.number) {
                    read.unread += 1;
                } else if let Err(reason) = read_state(app, &key, &stream.id, held, false) {
                    read.unread += 1;
                    read.stopped = refusals::stops_the_rest(&reason);
                }
            }
            PullRequestState::Merged => remove_merged_stream(app, &stream.id),
            PullRequestState::Closed => {}
        }
    }
    read
}

/// RPR-FR-GXVM: read the pull request of every stream now, after the read that
/// runs, if one does. Answers how many states could not be read. The watch of
/// the waiting runs follows on a thread of its own, so the answer does not wait
/// for it.
pub(super) fn refresh_streams_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> u32 {
    // RPR-FR-FZRA: the author asked, so each pull request is read.
    refusals::clear_project(&queue::project_key(app));
    let read = {
        let _one = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        read_streams(app)
    };
    if !read.stopped {
        let handle = app.clone();
        super::background(app, move || watch_and_merge(&handle));
    }
    read.unread
}

/// AWK-FR-QZLN, FMR-FR-NSTX: the watch of the waiting runs, then the merges that
/// the rule makes for the pull requests that the watch read.
fn watch_and_merge<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let read = crate::graduation::assist::watch(app);
    crate::factory::merge_rule::merge_when_green(app, &read);
    // FOR-FR-XMOT: the waits for other projects end on the same schedule.
    crate::factory::orchestrator::outside::refresh(app);
}

/// Ends the read of a project, also when the read panics.
struct ReadingGuard(String);

impl Drop for ReadingGuard {
    fn drop(&mut self) {
        reads().end(&self.0);
    }
}

/// RPR-FR-ONCM: the hook of the two schedules (GPP-FR-NLPG, UFM-FR-KWDJ). It starts one
/// background read and returns at once. A read of the project that is still
/// running makes the next call do nothing.
pub fn refresh_open_pull_requests_in_background<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    read_in_background(app, Instant::now());
}

fn read_in_background<R: tauri::Runtime>(app: &tauri::AppHandle<R>, now: Instant) {
    let key = queue::project_key(app);
    if !reads().begin(&key, now) {
        return;
    }
    let reading = ReadingGuard(key);
    let handle = app.clone();
    super::background(app, move || {
        let _reading = reading;
        let read = {
            let _one = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            read_streams(&handle)
        };
        // AWK-FR-QZLN: the watch of the waiting runs reads on the same schedule.
        // RPR-FR-LAWK: it sends nothing where GitHub stopped this read.
        if !read.stopped {
            watch_and_merge(&handle);
        }
    });
}

/// RPR-FR-ZGIX: read the pull requests of the project of the context, where no
/// schedule of a window did it.
pub(in crate::graduation) fn read_where_due<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    now: Instant,
) {
    if app.open_project_state().and_then(|state| state.root()).is_none() {
        return;
    }
    if !reads().is_due(&queue::project_key(app), now) {
        return;
    }
    logging::log_debug(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "reading the pull requests of runs with no window",
        log_fields! {},
    );
    read_in_background(app, now);
}

/// RPR-FR-ZGIX: one look of the timer, at each open project in its own context.
pub(in crate::graduation) fn look<R: tauri::Runtime>(app: &tauri::AppHandle<R>, now: Instant) {
    crate::project_scope::for_each_project(app, || read_where_due(app, now));
}

/// RPR-FR-ZGIX: start the timer of the reads. Called once at application setup.
pub fn start_pull_request_timer<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let app = app.clone();
    crate::project_scope::context::spawn(async move {
        let mut ticker = tokio::time::interval(LOOK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let work = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || look(&work, Instant::now()))
                .await
                .join_logged(&app, "pull_request_timer");
        }
    });
}
