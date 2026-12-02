//! The read and the update of a worktree's branch from the remote default
//! branch (`GTC-git.md` GTC-FR-QXHP .. GTC-FR-JVJT). The update is the
//! reconcile of a pull with the default ref in place of the upstream.

use std::path::{Path, PathBuf};

use super::commands::project_root;
use super::pull_reconcile::{default_branch_of, reconcile_from};
use super::update_git;
use crate::git::{self as gtc, DefaultBranchUpdate, PullReconcileOutcome, PullStrategy};
use crate::graduation::PullSource;
use crate::log_fields;
use crate::logging::{self, Domain};

/// GTC-FR-AKAP: the worktree `worktree_path` names, validated, and whether it
/// is the worktree that roots the project.
fn target_worktree<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    worktree_path: &str,
) -> Result<(PathBuf, bool), String> {
    let root = project_root(app)?;
    let context = crate::worktree::context_for(&root)?;
    let wanted = crate::changes::canonicalize_lenient(Path::new(worktree_path));
    let entry = context
        .worktrees
        .iter()
        .find(|entry| crate::changes::canonicalize_lenient(Path::new(&entry.path)) == wanted)
        .ok_or_else(|| gtc::ERR_UNKNOWN_WORKTREE.to_string())?;
    if entry.is_missing {
        return Err(gtc::ERR_WORKTREE_MISSING.to_string());
    }
    if super::stream_at_path(app, Path::new(&entry.path)).is_some() {
        return Err(gtc::ERR_BRANCH_BELONGS_TO_WORK_STREAM.to_string());
    }
    Ok((PathBuf::from(&entry.path), entry.is_active))
}

/// GTC-FR-QXHP / GTC-FR-SOWR / GTC-FR-LLEC: what an update from the default
/// branch brings into the branch of the worktree at `worktree_path`. Reads
/// local refs alone and writes nothing.
pub fn read_default_branch_update<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    worktree_path: &str,
) -> Result<DefaultBranchUpdate, String> {
    let read = || -> Result<DefaultBranchUpdate, String> {
        let (path, _) = target_worktree(app, worktree_path)?;
        let holder = crate::changes::open_repo(&path)?;
        let up = gtc::resolve_default_upstream(&holder)?;
        let (ahead, behind) =
            holder.graph_ahead_behind(up.local, up.remote).map_err(|e| e.to_string())?;
        Ok(DefaultBranchUpdate {
            worktree_path: path.to_string_lossy().into_owned(),
            branch: up.branch.clone(),
            default_branch: default_branch_of(&up.upstream).to_string(),
            default_ref: up.upstream.clone(),
            local_tip: up.local.to_string(),
            default_tip: up.remote.to_string(),
            ahead: u32::try_from(ahead).unwrap_or(u32::MAX),
            behind: u32::try_from(behind).unwrap_or(u32::MAX),
            missing_commits: update_git::missing_commits(&holder, up.local, up.remote),
            has_upstream: gtc::has_upstream(&holder),
            rebase_allowed: gtc::rebase_allowed(&holder, &up),
        })
    };
    let result = read();
    match &result {
        Ok(update) => logging::log_debug(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "default branch update read",
            log_fields! {
                "behind" => update.behind,
                "ahead" => update.ahead,
                "rebaseAllowed" => update.rebase_allowed,
            },
        ),
        Err(error) => logging::log_warn(
            app,
            &logging::BUFFER,
            &[Domain::Backend],
            "default branch update read refused",
            log_fields! { "error" => super::pull_reconcile::error_code(error) },
        ),
    }
    result
}

/// GTC-FR-USMQ: `update_from_default_branch`, on the calling thread. Answers
/// the outcome and whether the worktree roots the project.
pub fn update_from_default_branch_blocking<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    worktree_path: &str,
    strategy: PullStrategy,
    local_tip: &str,
    default_tip: &str,
) -> (PullReconcileOutcome, bool) {
    logging::log_info(
        app,
        &logging::BUFFER,
        &[Domain::Backend],
        "update from default branch started",
        log_fields! { "strategy" => strategy.as_str() },
    );
    let target = target_worktree(app, worktree_path);
    let is_active = target.as_ref().is_ok_and(|(_, active)| *active);
    let root = target.map(|(path, _)| path);
    let outcome =
        reconcile_from(app, root, PullSource::DefaultBranch, strategy, local_tip, default_tip);
    (outcome, is_active)
}
