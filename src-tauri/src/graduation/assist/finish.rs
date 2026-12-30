//! The end of an attempt after a `ready` review (`AWK-assisted-work.md`
//! AWK-FR-PVGT, AWK-FR-QIRL, AWK-FR-WLOE), or of a clean update with no turn
//! (AWK-FR-VKTD, AWK-FR-HJRM): commit, push with no force, wait.

use std::path::Path;

use super::super::pull_request_end::gateway::{self, Site};
use super::super::*;
use crate::graduation::branch_update::parents;
use crate::project::OpenProject as _;
use crate::project_scope::ProjectStores;

/// How an attempt whose review said `ready` ended.
pub(crate) enum Finished {
    Done,
    /// A conflict marker still stands in these paths, so nothing was committed.
    Markers(Vec<String>),
}

/// AWK-FR-VKTD: finish the attempt of `run` with no turn, where it is a clean
/// update. Answers whether it was one, so the loop ends.
pub(crate) fn finish_clean_update<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> bool {
    if !run.attempt().is_some_and(|attempt| attempt.clean_update) {
        return false;
    }
    // A clean update has no conflicting path, so no marker sends it back.
    let _ = finish_attempt(app, run, worktree);
    true
}

/// Commit what the attempt made, push the stream branch, and let the run wait
/// again.
pub(crate) fn finish_attempt<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> Finished {
    let Some(attempt) = run.attempt().cloned() else {
        return Finished::Done;
    };
    // AWK-FR-AUXP: the author can have changed the branch while the turns ran.
    if !super::branch::require_stream_branch(app, run, worktree, driver::phases::PART_REVIEW) {
        return Finished::Done;
    }
    let conflicting = attempt.context.as_ref().map(|c| c.conflicting_paths.as_slice());
    let markers = marked(run, worktree, conflicting.unwrap_or_default());
    if !markers.is_empty() {
        return Finished::Markers(markers);
    }
    // AWK-FR-SAKY: an attempt that ended already makes no commit.
    if super::attempt::ended_meanwhile(app, &run.id) {
        return Finished::Done;
    }
    let committed = if attempt.clean_update {
        commit_merge(run, worktree, &attempt)
    } else {
        commit(run, worktree, &attempt)
    };
    let head = match committed {
        Ok(head) => head,
        Err(reason) => {
            logging::log_warn(
                app,
                &BUFFER,
                &[Domain::Backend],
                "assisted work could not commit an attempt",
                log_fields! { "run_id" => run.id.clone(), "reason" => reason.clone() },
            );
            let _ = transitions::block(
                app,
                run,
                "assist_commit_failed",
                "The commit of the attempt could not be made.",
                "Continue the run.",
                driver::phases::PART_REVIEW,
            );
            return Finished::Done;
        }
    };
    // AWK-FR-SAKY, AWK-FR-XNAG: an attempt that ended pushes nothing.
    if super::attempt::ended_meanwhile(app, &run.id) {
        return Finished::Done;
    }
    run.base_commit = attempt.original_base.clone();
    if head == attempt.start_head {
        if attempt.clean_update {
            wait_up_to_date(app, run);
        } else {
            rest_unchanged(app, run);
        }
        return Finished::Done;
    }
    push(app, run, &head);
    Finished::Done
}

/// The paths that still hold a conflict marker in the tree that the commit
/// would hold.
fn marked(run: &GraduationRun, worktree: &Path, paths: &[String]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let derived = run.base_commit.as_deref().and_then(|base| run_tree(worktree, base).ok()?);
    let (Some(derived), Ok(repo)) = (derived, git2::Repository::open(worktree)) else {
        return Vec::new();
    };
    let Ok(tree) = repo.find_tree(derived.tree) else {
        return Vec::new();
    };
    let marked = |path: &&String| {
        tree.get_path(Path::new(path))
            .and_then(|entry| repo.find_blob(entry.id()))
            .is_ok_and(|blob| crate::streams::holds_marker(blob.content()))
    };
    paths.iter().filter(marked).cloned().collect()
}

/// Commit the work of the attempt and answer the head of the stream after it.
///
/// AWK-FR-EDVC: an attempt that merged has a commit with two parents, also where
/// its tree is the one of its first parent.
fn commit(
    run: &mut GraduationRun,
    worktree: &Path,
    attempt: &AssistAttempt,
) -> Result<String, String> {
    let text = |e: git2::Error| e.message().to_string();
    let base = run.base_commit.clone().ok_or_else(|| "no_base_commit".to_string())?;
    let message = message_of(run, attempt);
    let repo = git2::Repository::open(worktree).map_err(text)?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(text)?;
    // AWK-FR-GVMY: the head holds the merge already where the application stopped
    // between this commit and its push.
    let merged = |id: &&str| {
        let oid = git2::Oid::from_str(id).ok();
        oid.is_some_and(|oid| repo.graph_descendant_of(head.id(), oid).unwrap_or(false))
    };
    let updated = run.checkpoint.branch_update.merged_heads.clone();
    let Some(parent) = attempt.merge_parent.as_deref().filter(|id| !merged(id)) else {
        if let Some(committed) = commit_run_work(worktree, &base, &message, &updated)? {
            run.commits.push(committed.revision);
        }
        let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(text)?;
        return Ok(head.id().to_string());
    };
    let derived = run_tree(worktree, &base)?;
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    // RBU-FR-SFLC: the merge of the attempt and each branch update of the run.
    let heads: Vec<String> = std::iter::once(parent.to_string()).chain(updated).collect();
    let merged = parents::extra(&repo, head.id(), &heads)?;
    let tree = match derived {
        Some(derived) => repo.find_tree(derived.tree).map_err(text)?,
        None => {
            let base = git2::Oid::from_str(&base).map_err(text)?;
            repo.find_commit(base).and_then(|c| c.tree()).map_err(text)?
        }
    };
    if !parents::marked(&repo, head.tree_id(), tree.id())?.is_empty() {
        return Err(parents::UNRESOLVED_CONFLICT.to_string());
    }
    let signature = repo.signature().map_err(text)?;
    let all: Vec<&git2::Commit<'_>> = std::iter::once(&head).chain(merged.iter()).collect();
    let oid =
        repo.commit(Some("HEAD"), &signature, &signature, &message, &tree, &all).map_err(text)?;
    let committed = repo.find_object(oid, None).map_err(text)?;
    repo.reset(&committed, git2::ResetType::Mixed, None).map_err(text)?;
    repo.cleanup_state().map_err(text)?;
    Ok(oid.to_string())
}

/// AWK-FR-VKTD: commit the merge of a clean update and answer the head of the
/// stream after it.
///
/// The tree is the merge of the two commits, and not the working copy: no review
/// reads it, so nothing that stands in the files can join it.
fn commit_merge(
    run: &GraduationRun,
    worktree: &Path,
    attempt: &AssistAttempt,
) -> Result<String, String> {
    let text = |e: git2::Error| e.message().to_string();
    let repo = git2::Repository::open(worktree).map_err(text)?;
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)?
        .ok_or_else(|| "the repository index is held by another write".to_string())?;
    let head = repo.head().and_then(|h| h.peel_to_commit()).map_err(text)?;
    let Some(parent) = attempt.merge_parent.as_deref() else {
        return Ok(head.id().to_string());
    };
    let parent = git2::Oid::from_str(parent).map_err(text)?;
    // AWK-FR-GVMY: the commit stands already, and waits for its push.
    if repo.graph_descendant_of(head.id(), parent).map_err(text)? {
        return Ok(head.id().to_string());
    }
    let merged = repo.find_commit(parent).map_err(text)?;
    let mut index = repo.merge_commits(&head, &merged, None).map_err(text)?;
    if index.has_conflicts() {
        return Err("merge_conflict".to_string());
    }
    let tree = index.write_tree_to(&repo).and_then(|id| repo.find_tree(id)).map_err(text)?;
    let signature = repo.signature().map_err(text)?;
    let message = message_of(run, attempt);
    let oid = repo
        .commit(Some("HEAD"), &signature, &signature, &message, &tree, &[&head, &merged])
        .map_err(text)?;
    let committed = repo.find_object(oid, None).map_err(text)?;
    repo.reset(&committed, git2::ResetType::Mixed, None).map_err(text)?;
    repo.cleanup_state().map_err(text)?;
    Ok(oid.to_string())
}

fn message_of(run: &GraduationRun, attempt: &AssistAttempt) -> String {
    let number = run.pull_request.as_ref().map(|held| held.number).unwrap_or_default();
    let has = |kind| attempt.triggers.iter().any(|t| t.kind == kind);
    let title = if has(AssistTriggerKind::FailedCheck) {
        "Fix the failed checks"
    } else if has(AssistTriggerKind::Conflict) && !attempt.clean_update {
        "Resolve the merge conflicts"
    } else {
        "Update from the target branch"
    };
    format!("{title}\n\nAssisted work on pull request #{number}.")
}

/// AWK-FR-WLOE: no new commit, so the same failure stands on the same head.
fn rest_unchanged<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) {
    let assist = run.assist.get_or_insert_default();
    assist.attempt = None;
    assist.note(AssistActionKind::NoChange, crate::notes::now_rfc3339());
    assist.wait_reason = assist.read.as_ref().map(super::triggers::wait_reason_of);
    run.rest =
        Some(GraduationRest::assist(REST_ASSIST_REPEATED_FAILURE, crate::notes::now_rfc3339()));
    super::log(app, run, "assisted work rested a run: an attempt changed nothing", log_fields! {});
    let _ = transitions::transition(app, run, GraduationRunState::AwaitingAuthor);
}

/// AWK-FR-HJRM: the branch holds its target already, because GitHub reported an
/// old state. The trigger keys stay, so the same report starts nothing again.
fn wait_up_to_date<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) {
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    // AWK-FR-XNAG: a stop that arrived meanwhile has written the run.
    if super::attempt::ended_meanwhile(app, &run.id) {
        return;
    }
    let assist = run.assist.get_or_insert_default();
    assist.attempt = None;
    assist.attempts_used = assist.attempts_used.saturating_sub(1);
    assist.note(AssistActionKind::BranchUpdated, crate::notes::now_rfc3339());
    assist.wait_reason = assist.read.as_ref().map(super::triggers::wait_reason_of);
    super::log(app, run, "assisted work found the branch up to date", log_fields! {});
    let _ = transitions::transition(app, run, GraduationRunState::Waiting);
}

/// AWK-FR-PVGT, AWK-FR-QIRL: push the stream branch, with no force. A failed
/// push keeps the commit on the local branch, and the next read can start an
/// attempt that pushes it.
fn push<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun, head: &str) {
    // The head is known before the push, so no read takes it for the author's.
    run.assist.get_or_insert_default().known_head = Some(head.to_string());
    let _ = runs::save_run_logged(app, run, "assist::push");
    let pushed = stream_site(app, run)
        .and_then(|(site, branch)| gateway::resolve(app).push(app, &site, &branch));
    // What ended the attempt while the push ran has written the run. The end of
    // the loop cleans the working copy.
    let state = app.try_project_store::<GraduationState>();
    let _write = state.as_ref().map(|state| state.write_guard());
    if super::attempt::ended_meanwhile(app, &run.id) {
        return;
    }
    let assist = run.assist.get_or_insert_default();
    let ended = assist.attempt.take().unwrap_or_default();
    let now = crate::notes::now_rfc3339();
    if pushed.is_ok() {
        run.pushed_head = Some(head.to_string());
    }
    match &pushed {
        Ok(()) => {
            // AWK-FR-HJRM: no agent worked, so the attempt does not count.
            if ended.clean_update {
                assist.attempts_used = assist.attempts_used.saturating_sub(1);
                assist.note(AssistActionKind::BranchUpdated, now);
            } else {
                assist.note(AssistActionKind::Pushed, now);
            }
            assist.wait_reason = Some(AssistWaitReason::WaitsForChecks);
        }
        Err(_) => {
            assist.handled_keys.retain(|key| !ended.triggers.iter().any(|t| &t.key == key));
            assist.note(AssistActionKind::PushRefused, now);
            assist.wait_reason = assist.read.as_ref().map(super::triggers::wait_reason_of);
        }
    }
    let code = pushed
        .err()
        .map(|reason| {
            crate::git::pull_requests::error_code(&crate::git::redact_credentials(&reason))
                .to_string()
        })
        .unwrap_or_else(|| "pushed".to_string());
    super::log(
        app,
        run,
        "assisted work ended an attempt with a push",
        log_fields! { "code" => code, "clean_update" => ended.clean_update },
    );
    let _ = transitions::transition(app, run, GraduationRunState::Waiting);
}

/// The project that pushes, and the branch of the run's stream.
fn stream_site<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Result<(Site, String), String> {
    let stream = crate::streams::stream_by_id(app, &run.stream_id)
        .ok_or_else(|| "stream_missing".to_string())?;
    let root = app.open_project_state().and_then(|state| state.root());
    let root = root.ok_or_else(|| ERR_NO_PROJECT_OPEN.to_string())?;
    Ok((Site { root, project_key: run.project_key.clone() }, stream.branch))
}
