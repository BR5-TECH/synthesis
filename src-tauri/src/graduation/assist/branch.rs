//! The branch that an attempt writes (`AWK-assisted-work.md` AWK-FR-AUXP,
//! AWK-FR-HWSB). A run can wait for days, and the author can check out another
//! branch in its working copy with Git.

use std::path::Path;

use super::super::*;

/// The blocker of a run whose working copy has another branch checked out.
const BRANCH_CHANGED: &str = "assist_branch_changed";

/// The branch of the run's stream. `None` where the stream has no record.
fn stream_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
) -> Option<String> {
    crate::streams::stream_by_id(app, &run.stream_id).map(|stream| stream.branch)
}

/// Whether the working copy has the branch of the run's stream checked out, and
/// a direct run stands on the branch it pinned (GRD-FR-VAUE). A detached `HEAD`
/// is no branch.
pub(super) fn may_write<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &GraduationRun,
    worktree: &Path,
) -> bool {
    commit_target_ok(run, worktree)
        && stream_branch(app, run)
            .is_some_and(|branch| super::super::direct::branch_of(worktree) == Some(branch))
}

/// Answers true where the attempt may write. Else the run rests `blocked`, and
/// nothing was written.
pub(super) fn require_stream_branch<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    run: &mut GraduationRun,
    worktree: &Path,
    resume_part: &str,
) -> bool {
    if may_write(app, run, worktree) {
        return true;
    }
    let (code, message, clears_by) = if !commit_target_ok(run, worktree) {
        (
            ERR_DIRECT_TARGET_CHANGED,
            "The worktree is no longer on the branch this run was started on.".to_string(),
            "Check the pinned branch out again, then continue the run.".to_string(),
        )
    } else if let Some(branch) = stream_branch(app, run) {
        (
            BRANCH_CHANGED,
            format!("The stream working copy is not on the branch `{branch}`."),
            format!("Check out the branch `{branch}` there, then continue the run."),
        )
    } else {
        (
            "stream_missing",
            "The work stream of this run is not there.".to_string(),
            "Discard the run.".to_string(),
        )
    };
    logging::log_warn(
        app,
        &BUFFER,
        &[Domain::Backend],
        "assisted work wrote nothing: the working copy has another branch",
        log_fields! { "run_id" => run.id.clone(), "code" => code },
    );
    let _ = transitions::block(app, run, code, message, clears_by, resume_part);
    false
}
