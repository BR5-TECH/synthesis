//! The preparation of an attempt before its first turn (`AWK-assisted-work.md`
//! AWK-FR-AUXP, AWK-FR-EDVC, AWK-FR-GQJS, AWK-FR-IOWZ): bring the stream up to
//! its remote, merge the target where the trigger asks for it, and collect the
//! context.

use std::path::Path;

use git2::{Oid, Repository};

use super::super::pull_request_end::gateway::{self, Site};
use super::super::*;
use super::context;
use crate::project::OpenProject as _;

/// The answer of a preparation that writes nothing more, because its attempt
/// ended or its run came to rest. The state of the run stands.
const STOPPED: &str = "assist_preparation_stopped";

/// The blocker of a run whose preparation failed (AWK-FR-HWSB).
pub(super) const PREPARE_FAILED: &str = "assist_prepare_failed";

/// Prepare the attempt of `run`, where it has one that is not prepared yet.
/// Answers false where the run came to rest, so its loop ends.
pub(crate) fn prepare_attempt<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> bool {
    let Some(mut attempt) = run.attempt().cloned() else {
        return true;
    };
    if attempt.triggers.iter().any(|t| t.kind == AssistTriggerKind::ChangesRequested) {
        let _ = super::attempt::end_with_review(app, &run.id);
        return false;
    }
    // AWK-FR-AUXP: before each dispatch, so no turn writes on another branch.
    let part =
        run.checkpoint.resume_part.clone().unwrap_or_else(|| driver::phases::PART_WORK.to_string());
    if !super::branch::require_stream_branch(app, run, worktree, &part) {
        return false;
    }
    if attempt.prepared {
        return true;
    }
    // AWK-FR-HWSB: what a preparation that did not finish left is kept on the
    // ref of abandoned work, and the working copy goes back to the head.
    if attempt.preparing {
        if let Err(reason) = super::attempt::keep_and_restore(worktree, &run.id, None) {
            return blocked(app, run, reason);
        }
        attempt.preparing = false;
        // Stored at once, so no later restore takes the work of the author.
        match clear_preparing(app, run) {
            Ok(false) => {}
            Ok(true) => return false,
            Err(reason) => return blocked(app, run, reason),
        }
    }
    if !require_clean(app, run, worktree) {
        return false;
    }
    match prepared(app, run, worktree, attempt) {
        Ok(attempt) => {
            let conflicts = attempt.context.as_ref().map_or(0, |c| c.conflicting_paths.len());
            super::log(
                app,
                run,
                "assisted work prepared an attempt",
                log_fields! { "clean_update" => attempt.clean_update, "conflicts" => conflicts as i64 },
            );
            let base = run.base_commit.clone();
            let ended = write_attempt(app, run, |fresh| {
                fresh.base_commit = base;
                let assist = fresh.assist.get_or_insert_default();
                assist.attempt = Some(attempt);
                assist.postponed = 0;
                let reason = super::triggers::wait_reason(fresh);
                fresh.assist.get_or_insert_default().wait_reason = Some(reason);
            });
            // AWK-FR-SAKY: an attempt that ended meanwhile starts no turn. The
            // end of the loop restores the working copy.
            matches!(ended, Ok(false))
        }
        Err(reason) if reason == STOPPED => false,
        // AWK-FR-XNAG: a failure of an ended attempt writes nothing over the end.
        Err(_) if super::attempt::ended_meanwhile(app, &run.id) => false,
        Err(reason) if temporary(&reason) => postpone(app, run, reason),
        Err(reason) => blocked(app, run, reason),
    }
}

/// AWK-FR-GQJS: answers true where the working copy holds no uncommitted work.
/// Else the run came to rest.
fn require_clean<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> bool {
    match is_dirty(worktree) {
        Ok(false) => true,
        Ok(true) => {
            rest_dirty(app, run);
            false
        }
        Err(reason) => blocked(app, run, reason),
    }
}

/// Store that the working copy holds no writes of a preparation. Answers whether
/// the attempt was ended.
fn clear_preparing<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
) -> Result<bool, String> {
    write_attempt(app, run, |fresh| {
        if let Some(attempt) = fresh.assist.as_mut().and_then(|a| a.attempt.as_mut()) {
            attempt.preparing = false;
        }
    })
}

/// Write the preparation into the record as it stands now, so what a command or
/// a read wrote meanwhile stays. Answers whether the attempt was ended.
fn write_attempt<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    change: impl FnOnce(&mut GraduationRun),
) -> Result<bool, String> {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let mut fresh = runs::load_run(app, &run.id)?;
    let Some(stored) = fresh.attempt() else {
        return Ok(true);
    };
    let ending = stored.ending;
    change(&mut fresh);
    if let Some(attempt) = fresh.assist.as_mut().and_then(|a| a.attempt.as_mut()) {
        attempt.ending = ending;
    }
    runs::save_run_logged(app, &mut fresh, "assist::prepare_attempt")?;
    *run = fresh;
    Ok(ending.is_some())
}

/// AWK-FR-BKVP: how many preparations in a row can meet a GitHub that does not
/// answer before the author must look.
const MAX_POSTPONED: u32 = 3;

/// AWK-FR-BKVP: whether a later try can succeed with no act of the author.
fn temporary(reason: &str) -> bool {
    let code = crate::git::pull_requests::error_code(reason);
    code == crate::github_gate::ERR_RATE_LIMITED
        || code == crate::github_tokens::ERR_GITHUB_UNREACHABLE
}

/// AWK-FR-BKVP: let the run wait again, as if the attempt had not started. The
/// preparation reads GitHub before its first write, so nothing is left to clean.
fn postpone<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: String,
) -> bool {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    let Ok(mut fresh) = runs::load_run(app, &run.id) else {
        return false;
    };
    // AWK-FR-SAKY: what ended the attempt meanwhile has written the run.
    if fresh.attempt().is_none_or(|attempt| attempt.ending.is_some()) {
        return false;
    }
    let assist = fresh.assist.get_or_insert_default();
    assist.postponed += 1;
    if assist.postponed >= MAX_POSTPONED {
        assist.postponed = 0;
        *run = fresh;
        return blocked(app, run, reason);
    }
    let tried = assist.attempt.take().map(|a| a.triggers).unwrap_or_default();
    assist.handled_keys.retain(|key| !tried.iter().any(|t| &t.key == key));
    assist.attempts_used = assist.attempts_used.saturating_sub(1);
    assist.note(AssistActionKind::Postponed, crate::notes::now_rfc3339());
    assist.wait_reason = assist.read.as_ref().map(super::triggers::wait_reason_of);
    super::log(
        app,
        &fresh,
        "assisted work postponed an attempt: github did not answer",
        log_fields! { "code" => crate::git::pull_requests::error_code(&reason).to_string() },
    );
    let _ = transitions::transition(app, &mut fresh, GraduationRunState::Waiting);
    *run = fresh;
    false
}

fn blocked<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    reason: String,
) -> bool {
    let code =
        crate::git::pull_requests::error_code(&crate::git::redact_credentials(&reason)).to_string();
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend, Domain::Remote],
        "assisted work could not prepare the stream",
        log_fields! { "run_id" => run.id.clone(), "code" => code },
    );
    let _ = transitions::block(
        app,
        run,
        PREPARE_FAILED,
        "The stream branch could not be brought up to date.",
        "Check the connection and the token, then continue the run.",
        driver::phases::PART_WORK,
    );
    false
}

/// AWK-FR-GQJS: the run writes nothing to a working copy that holds work which
/// no attempt made.
fn rest_dirty<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) {
    if let Some(assist) = run.assist.as_mut() {
        assist.attempt = None;
        assist.handled_keys.clear();
        assist.attempts_used = assist.attempts_used.saturating_sub(1);
    }
    run.rest = Some(GraduationRest::assist(REST_ASSIST_STREAM_DIRTY, crate::notes::now_rfc3339()));
    super::log(
        app,
        run,
        "assisted work rested a run: the stream holds uncommitted work",
        log_fields! {},
    );
    let _ = transitions::transition(app, run, GraduationRunState::AwaitingAuthor);
}

fn text(e: git2::Error) -> String {
    e.message().to_string()
}

/// Whether the working copy holds uncommitted work or a merge in progress.
fn is_dirty(worktree: &Path) -> Result<bool, String> {
    let repo = Repository::open(worktree).map_err(text)?;
    if repo.state() != git2::RepositoryState::Clean {
        return Ok(true);
    }
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true).include_ignored(false);
    let statuses = repo.statuses(Some(&mut options)).map_err(text)?;
    Ok(statuses.iter().any(|entry| {
        entry.path().is_ok_and(|path| {
            !driver::checks_folder::is_check_path(path)
                && !plan_updates::scratch::is_scratch_path(path)
        })
    }))
}

fn prepared<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    mut attempt: AssistAttempt,
) -> Result<AssistAttempt, String> {
    let stream = crate::streams::stream_by_id(app, &run.stream_id)
        .ok_or_else(|| "stream_missing".to_string())?;
    // AWK-FR-EDVC: GitHub can have given the pull request another base after the
    // run recorded its target.
    let present = run.assist.as_ref().and_then(|a| a.read.as_ref()).map(|r| &r.target_branch);
    let target = present
        .filter(|branch| !branch.is_empty())
        .or(run.target_branch.as_ref())
        .cloned()
        .ok_or_else(|| "no_target_branch".to_string())?;
    let number = run.pull_request.as_ref().map(|held| held.number).unwrap_or_default();
    let root = app.open_project_state().and_then(|state| state.root());
    let site = Site {
        root: root.ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?,
        project_key: run.project_key.clone(),
    };
    let tips = gateway::resolve(app).fetch_tips(app, &site, &stream.branch, &target)?;
    // Each read of GitHub comes before the first write of the working copy.
    let checks = failed_checks(run, &attempt);
    let logs = gateway::resolve(app).check_logs(app, &site, number, &checks)?;
    let repo = Repository::open(worktree).map_err(text)?;
    let oid = |id: &str| Oid::from_str(id).map_err(text);
    let (remote_head, target_tip) = (oid(&tips.head)?, oid(&tips.base)?);
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    // The author can have worked in the working copy while GitHub was read, so
    // the checks of AWK-FR-AUXP and AWK-FR-GQJS run again on the record as it
    // stands now.
    *run = runs::load_run(app, &run.id)?;
    if run.attempt().is_none_or(|stored| stored.ending.is_some())
        || !super::branch::require_stream_branch(app, run, worktree, driver::phases::PART_WORK)
        || !require_clean(app, run, worktree)
    {
        return Err(STOPPED.to_string());
    }
    // An attempt that ended while GitHub was read writes nothing.
    let marked = write_attempt(app, run, |fresh| {
        if let Some(attempt) = fresh.assist.as_mut().and_then(|a| a.attempt.as_mut()) {
            attempt.preparing = attempt.ending.is_none();
        }
    })?;
    if marked {
        return Err(STOPPED.to_string());
    }
    let written = bring_branches(&repo, &attempt, remote_head, target_tip);
    let brought = written.and_then(|brought| Ok((brought, conflicting_paths(&repo)?)));
    let ((merge_parent, base), conflicts) = match brought {
        Ok(brought) => brought,
        Err(reason) => {
            restore(&repo);
            // Nothing of this preparation is left, so a later end of the
            // attempt restores nothing.
            if matches!(is_dirty(worktree), Ok(false)) {
                clear_preparing(app, run)?;
            }
            return Err(reason);
        }
    };
    attempt.merge_parent = merge_parent;
    attempt.start_head = tips.head.clone();
    attempt.target_tip = tips.base.clone();
    // AWK-FR-VKTD: nothing to repair and nothing to resolve asks for no agent.
    attempt.clean_update = conflicts.is_empty()
        && !attempt.triggers.iter().any(|t| t.kind == AssistTriggerKind::FailedCheck);
    attempt.context = Some(input_of(&attempt, target, conflicts, checks, &logs));
    attempt.prepared = true;
    attempt.preparing = false;
    run.base_commit = Some(base);
    Ok(attempt)
}

/// Bring the stream up to its remote head, and merge the target where a trigger
/// asks for it. Answers the second parent of the commit of the attempt, and the
/// commit that the work of the attempt is measured from.
fn bring_branches(
    repo: &Repository,
    attempt: &AssistAttempt,
    remote_head: Oid,
    target_tip: Oid,
) -> Result<(Option<String>, String), String> {
    let mut merge_parent = bring_up_to(repo, remote_head)?.map(|id| id.to_string());
    let merges = attempt.triggers.iter().any(|t| t.kind.merges_target());
    let head = head_of(repo)?;
    if merges && merge_parent.is_none() && !holds(repo, head, target_tip)? {
        merge_into_working_copy(repo, target_tip)?;
        merge_parent = Some(target_tip.to_string());
    }
    // The review reads the change of the whole pull request, so the run is
    // measured from where the stream and the target meet.
    let base = match merge_parent.as_deref().filter(|_| merges) {
        Some(parent) => parent.to_string(),
        None => repo.merge_base(head, target_tip).map_err(text)?.to_string(),
    };
    Ok((merge_parent, base))
}

/// AWK-FR-HWSB: the working copy was clean before the preparation, so a failed
/// one drops what it wrote.
fn restore(repo: &Repository) {
    if repo.state() == git2::RepositoryState::Clean {
        return;
    }
    if let Ok(head) = repo.head().and_then(|head| head.peel_to_commit()) {
        let _ = repo.reset(head.as_object(), git2::ResetType::Hard, None);
    }
    let _ = repo.cleanup_state();
}

fn head_of(repo: &Repository) -> Result<Oid, String> {
    Ok(repo.head().and_then(|h| h.peel_to_commit()).map_err(text)?.id())
}

/// Whether `head` holds the commit `tip`.
fn holds(repo: &Repository, head: Oid, tip: Oid) -> Result<bool, String> {
    Ok(head == tip || repo.graph_descendant_of(head, tip).map_err(text)?)
}

/// AWK-FR-AUXP: bring the local stream branch up to the remote head, by a
/// fast-forward or a merge, never a rebase. Answers the second parent of a merge
/// that left conflicts, which the commit of the attempt closes.
fn bring_up_to(repo: &Repository, remote: Oid) -> Result<Option<Oid>, String> {
    let head = head_of(repo)?;
    if holds(repo, head, remote)? {
        return Ok(None);
    }
    let commit = repo.find_commit(remote).map_err(text)?;
    if repo.graph_descendant_of(remote, head).map_err(text)? {
        repo.reset(commit.as_object(), git2::ResetType::Hard, None).map_err(text)?;
        return Ok(None);
    }
    merge_into_working_copy(repo, remote)?;
    if repo.index().map_err(text)?.has_conflicts() {
        return Ok(Some(remote));
    }
    let signature = repo.signature().map_err(text)?;
    let tree = repo.index().and_then(|mut index| index.write_tree()).map_err(text)?;
    let tree = repo.find_tree(tree).map_err(text)?;
    let parent = repo.find_commit(head).map_err(text)?;
    let message = "Merge the remote stream branch";
    repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &[&parent, &commit])
        .map_err(text)?;
    repo.cleanup_state().map_err(text)?;
    Ok(None)
}

/// Merge `tip` into the working copy and commit nothing. A conflict stays in the
/// files.
fn merge_into_working_copy(repo: &Repository, tip: Oid) -> Result<(), String> {
    let annotated = repo.find_annotated_commit(tip).map_err(text)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.allow_conflicts(true).conflict_style_merge(true);
    repo.merge(&[&annotated], None, Some(&mut checkout)).map_err(text)
}

/// The paths that the merge left in conflict.
fn conflicting_paths(repo: &Repository) -> Result<Vec<String>, String> {
    let index = repo.index().map_err(text)?;
    if !index.has_conflicts() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<String> = Vec::new();
    for conflict in index.conflicts().map_err(text)? {
        let conflict = conflict.map_err(text)?;
        let entry = conflict.our.or(conflict.their).or(conflict.ancestor);
        if let Some(entry) = entry {
            paths.push(String::from_utf8_lossy(&entry.path).into_owned());
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// The failed checks of the last read, where one of them started the attempt.
fn failed_checks(run: &GraduationRun, attempt: &AssistAttempt) -> Vec<FailedCheck> {
    let read = run.assist.as_ref().and_then(|a| a.read.as_ref());
    read.filter(|_| attempt.triggers.iter().any(|t| t.kind == AssistTriggerKind::FailedCheck))
        .map(|read| read.failed_checks.clone())
        .unwrap_or_default()
}

/// AWK-FR-IOWZ: the context that each turn of the attempt carries.
fn input_of(
    attempt: &AssistAttempt,
    target_branch: String,
    conflicting_paths: Vec<String>,
    checks: Vec<FailedCheck>,
    logs: &[String],
) -> MaintenanceInput {
    let mut triggers: Vec<AssistTriggerKind> = attempt.triggers.iter().map(|t| t.kind).collect();
    triggers.sort();
    triggers.dedup();
    let failed_checks = checks
        .into_iter()
        .map(|check| MaintenanceCheck {
            name: check.name,
            conclusion: check.conclusion,
            url: check.url,
            log_excerpt: String::new(),
        })
        .collect();
    let mut input = MaintenanceInput {
        triggers,
        target_branch,
        target_tip: attempt.target_tip.clone(),
        failed_checks,
        conflicting_paths,
        truncated: false,
    };
    context::add_logs(&mut input, logs);
    input
}
