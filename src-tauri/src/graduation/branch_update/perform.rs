//! One pending update, performed (`RBU-run-branch-update.md` RBU-FR-TJOG to
//! RBU-FR-MZEC).

use std::path::Path;

use super::merge::{Merge, MergePlan};
use super::*;
use crate::graduation::logs::{self, GraduationLogLevel, GraduationLogProducer, StructuredEvent};
use crate::graduation::pull_request_end::gateway::Site;
use crate::implementation_agents::CancellationToken;
use crate::project::OpenProject as _;

/// RBU contract surface: how many conflicting paths a record names.
const CONFLICTS_NAMED: usize = 200;

/// What the caller does after [`perform`].
pub(crate) enum Performed {
    /// The request is answered, or there was none.
    Done,
    /// RBU-FR-CZWN: a write stands partly done and could not be undone. The
    /// request stays, and no turn may run on these files.
    Unrestored,
    /// The loop was stopped, or the run cannot go on. The request stays.
    Stopped,
}

/// How one update ended, before it is recorded.
struct Outcome {
    result: BranchUpdateResult,
    target: Option<git2::Oid>,
    failure: Option<String>,
    conflicting_paths: Vec<String>,
    updated_paths: u32,
}

impl Outcome {
    fn plain(result: BranchUpdateResult, target: Option<git2::Oid>) -> Self {
        Self { result, target, failure: None, conflicting_paths: Vec::new(), updated_paths: 0 }
    }

    fn failed(code: impl Into<String>, target: Option<git2::Oid>) -> Self {
        Self { failure: Some(code.into()), ..Self::plain(BranchUpdateResult::Failed, target) }
    }
}

/// RBU-FR-TJOG: perform the pending update of `run` on its working copy.
pub(crate) async fn perform<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    cancellation: &CancellationToken,
) -> Performed {
    let Some(request) = run.checkpoint.branch_update.requested.clone() else {
        return Performed::Done;
    };
    // RBU-FR-CZWN: a write that did not end is undone before the next one.
    match apart_from_commands(app, run, cancellation, |run| recover(app, run, worktree)) {
        None => return Performed::Stopped,
        Some(false) => return Performed::Unrestored,
        Some(true) => {}
    }
    let source = source_branch(run);
    let root = app.open_project_state().and_then(|state| state.root());
    let fetched = match (source.clone(), root) {
        (None, _) => Err("no_source_branch".to_string()),
        (Some(_), None) => Err("fetch_failed".to_string()),
        (Some(source), Some(root)) => {
            let site = Site { root, project_key: run.project_key.clone() };
            log(app, &run.id, "graduation fetches the target of a run", "started");
            match fetch::tip(app, site, source, cancellation).await {
                fetch::Fetched::Tip(target) => Ok(target),
                fetch::Fetched::Failed(code) => Err(code),
                fetch::Fetched::Cancelled => {
                    log(app, &run.id, "graduation left a branch update for later", "cancelled");
                    return Performed::Stopped;
                }
            }
        }
    };
    // RBU-FR-BVKT: the fetch waits outside the hold, and nothing after it waits.
    let source = source.unwrap_or_default();
    let recorded = apart_from_commands(app, run, cancellation, |run| {
        let outcome = match fetched {
            Err(code) => Outcome::failed(code, None),
            Ok(target) => match merge_into(app, run, worktree, target) {
                Ok(Some(outcome)) => outcome,
                Ok(None) => return Err(Performed::Stopped),
                Err(code) => Outcome::failed(code, Some(target)),
            },
        };
        if run.checkpoint.branch_update.applying.is_some() {
            // The record keeps the trees, so a later recovery can write them back.
            let _ = crate::graduation::save_run_logged(app, run, "branch_update_unrestored");
            return Err(Performed::Unrestored);
        }
        let recorded = record(app, run, request, source, outcome);
        #[cfg(test)]
        probe::reached(&run.id, probe::At::Recorded);
        recorded
    });
    #[cfg(test)]
    probe::reached(&run.id, probe::At::Release);
    match recorded {
        None => Performed::Stopped,
        Some(Err(performed)) => performed,
        Some(Ok(outcome)) => report(app, run, outcome),
    }
}

/// RBU-FR-BVKT: run `step`, which waits for nothing, where no command of the
/// author can change the run during it. `None` where a command already
/// stopped, moved on, or ended the run. `step` then does not run.
fn apart_from_commands<R: tauri::Runtime, T>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    cancellation: &CancellationToken,
    step: impl FnOnce(&mut GraduationRun) -> T,
) -> Option<T> {
    let state = app.try_project_store::<GraduationState>();
    // Discard, Pause, and Continue take the same hold before they read the run.
    let _write = state.as_ref().map(|state| state.write_guard());
    let stored = crate::graduation::load_run(app, &run.id).map(|stored| stored.state);
    let left = match stored {
        Err(_) => Some("not_read"),
        Ok(stored) if stored != run.state || cancellation.is_cancelled() => Some("run_moved_on"),
        Ok(_) => None,
    };
    if let Some(outcome) = left {
        log(app, &run.id, "graduation left a branch update for later", outcome);
        return None;
    }
    Some(step(run))
}

/// RBU-FR-QDLB: record where a merge failed, and answer its typed code. No
/// message of Git goes out, because it can name a path.
fn failed_at<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run_id: &str,
    stage: &str,
    error: Option<&git2::Error>,
) -> String {
    let git = error.map(|e| format!("{:?}/{:?}", e.class(), e.code())).unwrap_or_default();
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation could not merge a branch update",
        log_fields! { "run_id" => run_id, "stage" => stage, "git" => git },
    );
    "merge_failed".to_string()
}

/// The merge and the write. `Ok(None)` is a run record that cannot be saved.
/// `Err` holds the typed code of a failure that changed nothing.
fn merge_into<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    target: git2::Oid,
) -> Result<Option<Outcome>, String> {
    let id = run.id.clone();
    let failed = |stage: &str, error: Option<&git2::Error>| failed_at(app, &id, stage, error);
    let base = run.base_commit.clone().ok_or_else(|| failed("base", None))?;
    let repo = git2::Repository::open(worktree).map_err(|e| failed("open", Some(&e)))?;
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)
        .ok()
        .flatten()
        .ok_or_else(|| failed("index_lock", None))?;
    let mut merged_heads = run.checkpoint.branch_update.merged_heads.clone();
    // RBU-FR-EBOR: an assisted attempt holds a merge of its own that is not
    // committed yet.
    merged_heads.extend(run.attempt().and_then(|attempt| attempt.merge_parent.clone()));
    let plan = merge::plan(worktree, &base, &merged_heads, target).map_err(|error| {
        if error == crate::streams::ERR_UNSUPPORTED_CONFLICT {
            failed("unsupported_conflict", None);
            error
        } else {
            failed("plan", None)
        }
    })?;
    let merge = match plan {
        MergePlan::UpToDate => {
            return Ok(Some(Outcome::plain(BranchUpdateResult::UpToDate, Some(target))));
        }
        MergePlan::Merge(merge) => merge,
    };
    let Merge { before_tree, merged_tree, new_base, conflicting_paths, updated_paths } = merge;
    match apply::moves_checked_out_submodule(worktree, before_tree, merged_tree) {
        Ok(false) => {}
        Ok(true) => return Err(crate::streams::ERR_UNSUPPORTED_CONFLICT.to_string()),
        Err(_) => return Err(failed("submodules", None)),
    }
    match apply::check_free(worktree, before_tree, merged_tree) {
        Ok(true) => {}
        Ok(false) => return Err("would_overwrite".to_string()),
        Err(_) => return Err(failed("check_free", None)),
    }
    // RBU contract surface: the merged base stays reachable.
    let base_ref = crate::git_exchange::update_base_ref(&run.id);
    repo.reference(&base_ref, new_base, true, "branch update of a run")
        .map_err(|e| failed("base_ref", Some(&e)))?;

    // RBU-FR-CZWN: saved before the first write, so a stop can be undone.
    run.checkpoint.branch_update.applying = Some(ApplyingUpdate {
        before_tree: before_tree.to_string(),
        merged_tree: merged_tree.to_string(),
    });
    if crate::graduation::save_run_logged(app, run, "apply_branch_update").is_err() {
        run.checkpoint.branch_update.applying = None;
        return Ok(None);
    }
    #[cfg(test)]
    probe::reached(&run.id, probe::At::Write);
    if apply::write(worktree, before_tree, merged_tree).is_err() {
        // A restore that fails too keeps `applying`, and recovery tries again.
        if apply::write(worktree, merged_tree, before_tree).is_ok() {
            run.checkpoint.branch_update.applying = None;
        }
        return Err(failed_at(app, &run.id, "write", None));
    }
    run.checkpoint.branch_update.applying = None;
    run.checkpoint.branch_update.merged_heads.push(target.to_string());
    run.base_commit = Some(new_base.to_string());
    Ok(Some(Outcome {
        conflicting_paths,
        updated_paths: u32::try_from(updated_paths.len()).unwrap_or(u32::MAX),
        ..Outcome::plain(BranchUpdateResult::Updated, Some(target))
    }))
}

/// RBU-FR-MZEC: record the update, and answer the request. `Err` where the run
/// cannot be saved.
fn record<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    request: BranchUpdateRequest,
    source_branch: String,
    outcome: Outcome,
) -> Result<Outcome, Performed> {
    let mut conflicting_paths = outcome.conflicting_paths.clone();
    conflicting_paths.truncate(CONFLICTS_NAMED);
    run.branch_updates.push(BranchUpdate {
        pass: request.pass,
        requested_at: request.requested_at,
        completed_at: crate::notes::now_rfc3339(),
        source_branch,
        target_commit: outcome.target.map(|target| target.to_string()),
        result: outcome.result,
        failure: outcome.failure.clone(),
        conflicting_paths,
        updated_paths: outcome.updated_paths,
    });
    super::take(run);
    let state = &mut run.checkpoint.branch_update;
    if outcome.result == BranchUpdateResult::Updated {
        state.idle_updates = 0;
        // The checks that the gate holds ran on other files.
        run.checkpoint.check_gate = None;
        run.checkpoint.continue_check_correction = None;
    } else {
        state.idle_updates = state.idle_updates.saturating_add(1);
    }
    crate::graduation::save_run_logged(app, run, "branch_update")
        .map_err(|_| Performed::Stopped)?;
    Ok(outcome)
}

/// RBU-FR-MZEC, RBU-FR-QDLB: the records of a saved update.
fn report<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    outcome: Outcome,
) -> Performed {
    let conflicts = outcome.conflicting_paths.len();
    let failure = outcome.failure.unwrap_or_default();
    logging::log_info(
        app,
        &BUFFER,
        &[Domain::Backend],
        "graduation performed a branch update",
        log_fields! {
            "run_id" => run.id.clone(),
            "outcome" => outcome.result.as_str(),
            "failure" => failure.clone(),
            "updated_paths" => i64::from(outcome.updated_paths),
            "conflicting_paths" => conflicts as i64,
        },
    );
    let level = match outcome.result {
        BranchUpdateResult::Failed => GraduationLogLevel::Warn,
        _ => GraduationLogLevel::Info,
    };
    let mut event = StructuredEvent::new(GraduationLogProducer::WorkTurn, "run branch updated")
        .at_level(level)
        .with("result", outcome.result.as_str())
        .with("updated_paths", u64::from(outcome.updated_paths))
        .with("conflicting_paths", conflicts as u64);
    if !failure.is_empty() {
        event = event.with("failure", failure);
    }
    if logs::emit(app, run, event) {
        Performed::Done
    } else {
        Performed::Stopped
    }
}

/// RBU-FR-CZWN: [`recover`] on the working copy of `run`, at launch and before
/// a discard. The caller holds the write guard of the project (RBU-FR-BVKT).
pub(crate) fn recover_run<R: tauri::Runtime>(app: &tauri::AppHandle<R>, run: &mut GraduationRun) {
    if run.checkpoint.branch_update.applying.is_none() {
        return;
    }
    if let Some(worktree) = crate::graduation::direct::target_worktree(app, run) {
        recover(app, run, &worktree);
    }
}

/// RBU-FR-CZWN: put back each path of a write that did not end. `false` where
/// that write still stands partly done.
fn recover<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
) -> bool {
    let Some(applying) = run.checkpoint.branch_update.applying.clone() else {
        return true;
    };
    #[cfg(test)]
    probe::reached(&run.id, probe::At::Write);
    let restored = write_back(worktree, &applying);
    if restored.is_ok() {
        run.checkpoint.branch_update.applying = None;
        let _ = crate::graduation::save_run_logged(app, run, "recover_branch_update");
    }
    let outcome = match restored {
        Ok(()) => "restored",
        Err(stage) => stage,
    };
    log(app, &run.id, "graduation undid a branch update that did not end", outcome);
    restored.is_ok()
}

/// Put back the paths of `applying`. `Err` holds the stage that failed.
fn write_back(worktree: &Path, applying: &ApplyingUpdate) -> Result<(), &'static str> {
    let repo = git2::Repository::open(worktree).map_err(|_| "not_restored_open")?;
    // A killed process runs no drop, so the lock of its write can still stand.
    crate::git::index_lock::IndexLock::discard_stale(&repo).map_err(|_| "not_restored_lock")?;
    let _lock = crate::git::index_lock::IndexLock::try_acquire(&repo)
        .ok()
        .flatten()
        .ok_or("not_restored_lock")?;
    let before = git2::Oid::from_str(&applying.before_tree).map_err(|_| "not_restored_record")?;
    let merged = git2::Oid::from_str(&applying.merged_tree).map_err(|_| "not_restored_record")?;
    apply::write(worktree, merged, before).map_err(|_| "not_restored_write")
}

/// What a test does while a write stands, and right after its hold ends.
#[cfg(test)]
pub(crate) mod probe {
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock, Mutex};

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(crate) enum At {
        /// A write of the working copy starts.
        Write,
        /// The record of the update is saved, and the hold still stands.
        Recorded,
        Release,
    }

    type Act = Arc<dyn Fn(At) + Send + Sync>;

    static ACTS: LazyLock<Mutex<HashMap<String, Act>>> = LazyLock::new(Default::default);

    pub(crate) fn set(run_id: &str, act: impl Fn(At) + Send + Sync + 'static) {
        ACTS.lock().unwrap().insert(run_id.to_string(), Arc::new(act));
    }

    pub(super) fn reached(run_id: &str, at: At) {
        let act = ACTS.lock().unwrap().get(run_id).cloned();
        if let Some(act) = act {
            act(at);
        }
    }
}
