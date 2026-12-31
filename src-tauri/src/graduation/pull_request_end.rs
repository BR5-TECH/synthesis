//! The pull request end of a run (`RPR-run-pull-request.md`).
//!
//! A task run, an OpenSpec change run and a direct stream run that reach
//! `completed` start the end. The end runs on a thread of its own and never
//! holds the run queue. It runs once for each completion, in this order: the
//! archive step, the push, the pull request (RPR-FR-SOHA). The stream branch is
//! the only branch it writes (RPR-FR-QQZA), and it merges nothing on the
//! author's machine (RPR-FR-SHYE).
//!
//! A project that cannot make a pull request ends with a push only. A refusal
//! or a failure of a step sets a typed note on the run, and the run stays
//! `completed` (RPR-FR-WWSJ). `create_run_pull_request` runs the end again.

mod commands;
mod fallback;
pub(crate) mod gateway;
mod records;
mod refresh;
pub(crate) mod refusals;
mod tickets;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::*;
use gateway::{PullRequestGateway, Site};

pub use commands::*;
pub(crate) use refresh::{apply_state, state_of};
#[cfg(test)]
pub(super) use refresh::{look, read_where_due, reads, Reads, READ_AGE};
pub use refresh::{refresh_open_pull_requests_in_background, start_pull_request_timer};
pub use refusals::forget_pull_request_refusals;

/// RPR-FR-TPMQ: the run is not one that ends in a pull request, or its stream
/// is gone.
pub const ERR_PULL_REQUEST_NOT_APPLICABLE: &str = "pull_request_not_applicable";

/// RPR-FR-SOHA: whether a run is of a kind that ends in a pull request: it has
/// a stream and a target branch, and it is not a merge, a pull, a rework, a
/// PR summary, or a drift run.
pub(crate) fn applies(run: &GraduationRun) -> bool {
    !run.stream_id.is_empty()
        && run.target_branch.is_some()
        && !run.is_merge()
        && !run.is_taskless()
        && !run.is_change_rework()
}

/// RPR-FR-TPMQ: whether the run holds a pull request that is `open` or
/// `merged`, which the end does not repeat.
fn holds_pull_request(run: &GraduationRun) -> bool {
    run.pull_request.as_ref().is_some_and(|held| held.state != PullRequestState::Closed)
}

/// RPR-FR-INSP: what the three commands answer.
pub(crate) fn status_of(run: &GraduationRun) -> RunPullRequestStatus {
    RunPullRequestStatus {
        target_branch: run.target_branch.clone(),
        pull_request: run.pull_request.clone(),
        pr_note: run.pr_note,
    }
}

/// Run `work` off the calling thread, with the project of the caller. Answers
/// whether it was started.
///
/// A test runs it at once, so its result does not depend on time, and only on an
/// application that bound a gateway: another test makes no end.
pub(super) fn background<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    work: impl FnOnce() + Send + 'static,
) -> bool {
    #[cfg(test)]
    {
        if !gateway::is_bound(app) {
            return false;
        }
        work();
        true
    }
    #[cfg(not(test))]
    {
        let _ = app;
        crate::project_scope::context::thread_spawn(work);
        true
    }
}

/// Whether a run ends in a pull request here. A test makes an end only on an
/// application that bound a gateway.
pub(super) fn can_make<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &GraduationRun) -> bool {
    #[cfg(test)]
    if !gateway::is_bound(app) {
        return false;
    }
    #[cfg(not(test))]
    let _ = app;
    applies(run)
}

/// RPR-FR-SOHA: the one call every completion of a run makes, from the funnel
/// of the run's state changes. It starts the end of a run that has one and
/// returns at once.
pub(super) fn start_after_completion<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) {
    if !applies(run) {
        return;
    }
    let (handle, run_id) = (app.clone(), run.id.clone());
    background(app, move || {
        if let Err(reason) = run_end(&handle, &run_id) {
            logging::log_warn(
                &handle,
                &BUFFER,
                &[Domain::Backend],
                "pull request end did not run",
                log_fields! { "run_id" => run_id.clone(), "code" => reason },
            );
        }
    });
}

/// One end at a time for each stream. A second one waits for the first, then
/// finds the pull request it made (RPR-FR-UCXK).
fn stream_turn(stream_id: &str) -> Arc<Mutex<()>> {
    static TURNS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut turns = TURNS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    turns.entry(stream_id.to_string()).or_default().clone()
}

/// RPR-FR-TPMQ: run the pull request end of a completed run, on the calling
/// thread, and answer what the run holds after it.
pub(crate) fn run_end<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
) -> Result<RunPullRequestStatus, String> {
    let run = runs::load_run(app, run_id)?;
    if !run.state.work_is_done() || !applies(&run) {
        return Err(ERR_PULL_REQUEST_NOT_APPLICABLE.to_string());
    }
    let turn = stream_turn(&run.stream_id);
    let _turn = turn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Read again under the turn: the end that held it may have recorded.
    let run = runs::load_run(app, run_id)?;
    if holds_pull_request(&run) {
        return Ok(status_of(&run));
    }
    let (Some(stream), Some(base)) =
        (crate::streams::stream_by_id(app, &run.stream_id), run.target_branch.clone())
    else {
        return Err(ERR_PULL_REQUEST_NOT_APPLICABLE.to_string());
    };
    let site =
        refresh::site_of(app, &run.project_key).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    let gateway = gateway::resolve(app);
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "pull request end started",
        log_fields! { "run_id" => run.id.clone(), "stream_id" => stream.id.clone() },
    );
    let outcome = end_steps(app, gateway.as_ref(), &site, &run, &stream, &base);
    match outcome {
        Ok(pull_request) => {
            records::record_pull_request(app, &run.id, &stream.id, &pull_request)?;
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "pull request end recorded a pull request",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "number" => pull_request.number,
                },
            );
            tickets::link(app, gateway.as_ref(), &site, &run, pull_request.number);
        }
        Err(note) => {
            records::record_note(app, &run.id, note)?;
            // RPR-FR-WWSJ: nothing waits for a merge, so the run completes.
            let mut noted = runs::load_run(app, &run.id)?;
            if noted.state == GraduationRunState::Waiting {
                transitions::transition(app, &mut noted, GraduationRunState::Completed)?;
            }
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "pull request end recorded a note",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "note" => note.as_str().to_string(),
                },
            );
        }
    }
    Ok(status_of(&runs::load_run(app, run_id)?))
}

/// RPR-FR-SOHA: the three steps, each of which stops the end with a note.
fn end_steps<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    gateway: &dyn PullRequestGateway<R>,
    site: &Site,
    run: &GraduationRun,
    stream: &crate::streams::WorkStream,
    base: &str,
) -> Result<RunPullRequest, PullRequestNote> {
    archive_step(app, run, stream)?;
    push_step(app, gateway, site, run, stream)?;
    pull_request_step(app, gateway, site, run, stream, base)
}

/// RPR-FR-TCDJ, RPR-FR-DOAV: the archive step. A refusal names its typed code
/// in the log, and the run holds the note `archive_refused`.
fn archive_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    stream: &crate::streams::WorkStream,
) -> Result<(), PullRequestNote> {
    match crate::openspec_archive::archive_stream_changes(app, stream) {
        Ok(archived) => {
            if !archived.is_empty() {
                logging::log_info(
                    app,
                    &BUFFER,
                    &[Domain::Backend],
                    "pull request end archived changes",
                    log_fields! { "run_id" => run.id.clone(), "archived" => archived.len() },
                );
            }
            Ok(())
        }
        Err(refusal) => {
            // OFP-FR-ETEN: a refusal for the content of a change gives its notice
            // once the step holds no guard.
            if let crate::openspec::Refusal::OpenSpec(failure) = &refusal {
                if let Some(change) = failure.change.as_ref() {
                    crate::openspec_archive::give_merge_notice(app, &stream.id, change, failure);
                }
            }
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "pull request end refused by the archive step",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "stream_id" => stream.id.clone(),
                    "code" => refusal.code().to_string(),
                },
            );
            Err(PullRequestNote::ArchiveRefused)
        }
    }
}

/// The note for an error of a remote operation: the cause where the project
/// cannot make a pull request, else `fallback`.
fn note_for(error: &str, fallback: PullRequestNote) -> PullRequestNote {
    use crate::github_tokens::{
        ERR_HOST_MISMATCH, ERR_SELECTION_REQUIRED, ERR_TOKEN_MISSING, ERR_UNKNOWN_TOKEN,
    };
    let code = crate::git::pull_requests::error_code(error);
    if code == crate::git::ERR_NO_REMOTE_CONFIGURED {
        PullRequestNote::NoRemote
    } else if code == crate::git::pull_requests::ERR_NOT_A_GITHUB_REMOTE {
        PullRequestNote::NotGithub
    } else if [ERR_TOKEN_MISSING, ERR_SELECTION_REQUIRED, ERR_HOST_MISMATCH, ERR_UNKNOWN_TOKEN]
        .contains(&code)
    {
        PullRequestNote::NoToken
    } else if code == gateway::ERR_APP_FAILED {
        PullRequestNote::GithubAppFailed
    } else {
        fallback
    }
}

/// The typed code of a failure, safe to log: no URL a transport error carries.
fn loggable_code(error: &str) -> String {
    // The cause of a failed App is a typed code too.
    if let Some(cause) = error.strip_prefix(gateway::ERR_APP_FAILED) {
        let cause = crate::git::pull_requests::error_code(cause.trim_start_matches([':', ' ']));
        return format!("{}: {cause}", gateway::ERR_APP_FAILED);
    }
    crate::git::pull_requests::error_code(&crate::git::redact_credentials(error)).to_string()
}

/// The commit of a local branch, or `None` where it cannot be read.
fn local_tip(root: &std::path::Path, branch: &str) -> Option<String> {
    let repo = crate::changes::open_repo(root).ok()?;
    let found = repo.find_branch(branch, git2::BranchType::Local).ok()?;
    let commit = found.get().peel_to_commit().ok()?;
    Some(commit.id().to_string())
}

/// FMR-FR-XANN: keep the head that the application pushed. Without it, no merge
/// is made by the rule.
fn keep_pushed_head<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    tip: Option<String>,
) {
    let kept = records::patch_run(app, run_id, |run| {
        run.pushed_head = tip;
        true
    });
    if let Err(reason) = kept {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend],
            "pull request end could not keep the pushed head",
            log_fields! { "run_id" => run_id.to_string(), "reason" => reason },
        );
    }
}

/// FMR-FR-VQLT, FMR-FR-LFBJ: merge the open pull request of a run where its head
/// is `head`, then read its state. The error is a typed code, with the reason
/// of GitHub after a colon.
pub(crate) fn merge_run_pull_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    head: &str,
) -> Result<(), String> {
    let run = runs::load_run(app, run_id)?;
    let held = run
        .pull_request
        .filter(|held| held.state == PullRequestState::Open)
        .ok_or_else(|| ERR_PULL_REQUEST_NOT_APPLICABLE.to_string())?;
    let site =
        refresh::site_of(app, &run.project_key).ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    gateway::resolve(app).merge(app, &site, held.number, head)?;
    // GitHub took the merge. A read that fails now is made again by the watch.
    let _ = refresh::read_state(app, &run.project_key, &run.stream_id, &held, false);
    Ok(())
}

/// EDN-FR-DZOC: push `branch` of the open project, with no force, for a commit that
/// no run made. The log has the code of a refusal, with no credential in it.
pub(crate) fn push_stream_branch_now<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    branch: &str,
) -> Result<(), PullRequestNote> {
    use crate::project::OpenProject as _;
    let pushed = app
        .open_project_state()
        .and_then(|project| Some(Site { root: project.root()?, project_key: project.slot_key() }))
        .ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())
        .and_then(|site| gateway::resolve(app).push(app, &site, branch));
    pushed.map_err(|reason| {
        logging::log_warn(
            app,
            &BUFFER,
            &[Domain::Backend, Domain::Remote],
            "accepted edit could not be pushed",
            log_fields! { "branch" => branch, "code" => loggable_code(&reason) },
        );
        note_for(&reason, PullRequestNote::PushFailed)
    })
}

/// RPR-FR-PVKG, RPR-FR-JOEU: push the stream branch. It never forces.
fn push_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    gateway: &dyn PullRequestGateway<R>,
    site: &Site,
    run: &GraduationRun,
    stream: &crate::streams::WorkStream,
) -> Result<(), PullRequestNote> {
    let tip = local_tip(&site.root, &stream.branch);
    match gateway.push(app, site, &stream.branch) {
        Ok(()) => {
            keep_pushed_head(app, &run.id, tip);
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "pull request end pushed the stream branch",
                log_fields! { "run_id" => run.id.clone(), "stream_id" => stream.id.clone() },
            );
            Ok(())
        }
        Err(reason) => {
            let note = note_for(&reason, PullRequestNote::PushFailed);
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "pull request end could not push the stream branch",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "stream_id" => stream.id.clone(),
                    "code" => loggable_code(&reason),
                },
            );
            Err(note)
        }
    }
}

/// RPR-FR-UCXK: the open pull request of the head and the base, if one stands.
fn find_open<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    gateway: &dyn PullRequestGateway<R>,
    site: &Site,
    head: &str,
    base: &str,
) -> Result<Option<RunPullRequest>, String> {
    let listed = gateway.open_pull_requests(app, site)?;
    let Some(found) = listed
        .into_iter()
        .find(|row| row.head_branch == head && row.base_branch == base && !row.head_is_fork)
    else {
        return Ok(None);
    };
    let detail = gateway.pull_request(app, site, found.number)?;
    Ok(Some(RunPullRequest {
        number: found.number,
        url: detail.url,
        state: PullRequestState::Open,
        head: head.to_string(),
        base: base.to_string(),
        created_at: found.created_at,
        state_checked_at: crate::notes::now_rfc3339(),
    }))
}

/// RPR-FR-MILL: the body of the pull request: the PR summary text of the head
/// and the base, else the run summary, else the fallback description.
fn body_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    title: &str,
    head: &str,
    base: &str,
) -> String {
    pr_summary_text(app, head, base)
        .or_else(|| run.run_summary.as_ref().map(|summary| summary.description.clone()))
        .unwrap_or_else(|| {
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend],
                "pull request end found no run summary and wrote the fallback description",
                log_fields! {
                    "run_id" => run.id.clone(),
                    "behaviors" => run.behaviors.len() as u64,
                },
            );
            fallback::description(title, &run.behaviors)
        })
}

/// The newest completed PR summary run of the head and the base that holds a
/// result.
fn pr_summary_text<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    head: &str,
    base: &str,
) -> Option<String> {
    let (fs, store_base) = (store::store_fs(app).ok()?, store::store_base(app).ok()?);
    let index = store::try_read_queue_index(&fs, &store_base, &queue::project_key(app)).ok()?;
    index
        .runs
        .iter()
        .rev()
        .filter(|entry| {
            entry.pr_summary
                && entry.pr_head == head
                && entry.state == GraduationRunState::Completed
        })
        .filter_map(|entry| runs::load_run(app, &entry.run_id).ok())
        .filter_map(|run| run.pr_summary)
        .filter(|data| data.base == base)
        .find_map(|data| data.result.map(|summary| summary.description))
}

/// RPR-FR-MILL, RPR-FR-UCXK, RPR-FR-CRRJ: record the open pull request of the
/// head and the base, and create one where none stands.
fn pull_request_step<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    gateway: &dyn PullRequestGateway<R>,
    site: &Site,
    run: &GraduationRun,
    stream: &crate::streams::WorkStream,
    base: &str,
) -> Result<RunPullRequest, PullRequestNote> {
    let head = stream.branch.as_str();
    match find_open(app, gateway, site, head, base) {
        Ok(Some(existing)) => return Ok(existing),
        Ok(None) => {}
        Err(reason) => return Err(failed_pull_request(app, run, "lookup", &reason)),
    }
    let name = run.listing_name();
    let title = if name.trim().is_empty() { stream.name.clone() } else { name };
    let body = body_for(app, run, &title, head, base);
    let request = crate::git::pull_requests::create::NewPullRequest {
        title: &title,
        body: &body,
        base,
        head,
        draft: false,
    };
    match gateway.create(app, site, &request) {
        Ok(created) => {
            let now = crate::notes::now_rfc3339();
            logging::log_info(
                app,
                &BUFFER,
                &[Domain::Backend, Domain::Remote],
                "pull request end created a pull request",
                log_fields! { "run_id" => run.id.clone(), "number" => created.number },
            );
            Ok(RunPullRequest {
                number: created.number,
                url: created.url,
                state: PullRequestState::Open,
                head: head.to_string(),
                base: base.to_string(),
                created_at: now.clone(),
                state_checked_at: now,
            })
        }
        Err(reason)
            if crate::git::pull_requests::error_code(&reason)
                == crate::git::ERR_PULL_REQUEST_EXISTS =>
        {
            match find_open(app, gateway, site, head, base) {
                Ok(Some(existing)) => Ok(existing),
                Ok(None) => Err(failed_pull_request(app, run, "create", &reason)),
                Err(again) => Err(failed_pull_request(app, run, "lookup", &again)),
            }
        }
        Err(reason) => Err(failed_pull_request(app, run, "create", &reason)),
    }
}

/// Log a failed lookup or creation, and choose its note.
fn failed_pull_request<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    step: &str,
    reason: &str,
) -> PullRequestNote {
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "pull request end could not make a pull request",
        log_fields! {
            "run_id" => run.id.clone(),
            "step" => step.to_string(),
            "code" => loggable_code(reason),
        },
    );
    note_for(reason, PullRequestNote::CreateFailed)
}
