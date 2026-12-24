//! The typed refusals this module answers with (GRD contract surface).

/// No project is open, so there is nothing to run against.
pub const ERR_NO_PROJECT_OPEN: &str = "no_project_open";
pub const ERR_DRAFT_NOT_FOUND: &str = "draft_not_found";
/// GSU-FR-IJEE: the draft is not a single prompt file.
pub const ERR_DRAFT_NOT_SINGLE_FILE: &str = "draft_not_single_file";
/// GSU-FR-IJEE / GRD-FR-DXWL: a non-terminal run already holds this draft.
pub const ERR_DRAFT_LOCKED: &str = "draft_locked_by_graduation";
/// GSU-FR-JBKZ: the request names no live stream of the project.
pub const ERR_UNKNOWN_STREAM: &str = "unknown_stream";
/// RPR-FR-TRNZ: the run has no branch to target with a pull request, because the
/// stream it joins records none.
pub const ERR_TARGET_BRANCH_REQUIRED: &str = "target_branch_required";
/// GRD-FR-QJHM: the run is not in a state this operation is accepted from.
pub const ERR_RUN_STATE_NOT_PERMITTED: &str = "run_state_not_permitted";
/// GRD-FR-LGDV: no run of that id.
pub const ERR_UNKNOWN_RUN: &str = "unknown_run";
/// GRD-FR-RHNP: the caller's index is not the one the run holds.
pub const ERR_QUEUE_POSITION_STALE: &str = "queue_position_stale";
/// GRD-FR-RHNP: the target index names no position of that queue.
pub const ERR_QUEUE_POSITION_OUT_OF_RANGE: &str = "queue_position_out_of_range";
/// GRD-FR-JOFE: a filed-away run is not one the author is arranging.
pub const ERR_RUN_ARCHIVED: &str = "run_archived";
/// GRD-FR-BLCR: the run made no commit, so there is nothing to revert.
pub const ERR_RUN_NOT_REVERTABLE: &str = "run_not_revertable";
/// GRD-FR-TMFL: the target's worktree holds uncommitted work, so nothing was
/// reverted.
pub const ERR_REVERT_WORKTREE_DIRTY: &str = "revert_worktree_dirty";
/// GRD-FR-TMFL: another write holds the index of the target's worktree.
pub const ERR_REVERT_INDEX_HELD: &str = "revert_index_held";
/// GRD-FR-TXNE: one commit does not revert cleanly, so nothing was reverted.
/// The refusal carries the commit: `revert_conflict: <first 12 characters>`.
pub const ERR_REVERT_CONFLICT: &str = "revert_conflict";
/// GRD-FR-TXNE: a revert failed part of the way and the files it wrote could
/// not be put back. The worktree needs the author's look.
pub const ERR_REVERT_RESTORE_FAILED: &str = "revert_restore_failed";
/// GSU-FR-SQRC: the image preflight's five refusals.
pub use crate::implementation_agents::refusal::VENDOR_IMAGE_UNCONFIGURED as ERR_VENDOR_IMAGE_UNCONFIGURED;
pub const ERR_VENDOR_IMAGE_INVALID: &str = "vendor_image_invalid";
pub use crate::implementation_agents::refusal::DOCKER_BACKEND_UNVERIFIED as ERR_DOCKER_BACKEND_UNVERIFIED;
/// GSU-FR-RQDS: Docker-in-Docker is enabled and its socket is not a usable Unix
/// socket. The refusal carries the path: `docker_socket_unavailable: <path>`.
pub use crate::implementation_agents::refusal::DOCKER_SOCKET_UNAVAILABLE as ERR_DOCKER_SOCKET_UNAVAILABLE;
pub use crate::implementation_agents::refusal::VENDOR_EXECUTION_UNSUPPORTED as ERR_VENDOR_EXECUTION_UNSUPPORTED;
/// GSU-FR-SZTZ: the active worktree holds no branch, so a direct run has none to
/// pin.
pub const ERR_DIRECT_WORKTREE_DETACHED: &str = "direct_worktree_detached";
/// GSU-FR-SZTZ: the active worktree holds a branch other than the one the
/// author confirmed.
pub const ERR_DIRECT_BRANCH_CHANGED: &str = "direct_branch_changed";
/// GSU-FR-SZTZ: the active worktree holds uncommitted paths.
pub const ERR_DIRECT_WORKTREE_DIRTY: &str = "direct_worktree_dirty";
/// GSU-FR-NPFB / GRD-FR-BSNI: the pinned worktree's directory is gone.
pub const ERR_DIRECT_WORKTREE_MISSING: &str = "direct_worktree_missing";
/// GRD-FR-VAUE: the pinned worktree no longer stands on the pinned branch, so
/// the commit was not made.
pub const ERR_DIRECT_TARGET_CHANGED: &str = "direct_target_changed";
/// GSU-FR-SZTZ: the project is in no Git repository, so it has no worktree.
pub const ERR_NOT_A_GIT_REPOSITORY: &str = "not_a_git_repository";
/// GRD-FR-JAUJ: the queue `pr:<head>` holds a PR summary run that is not
/// terminal. The refusal carries the run id: `pr_summary_active: <run-id>`.
pub const ERR_PR_SUMMARY_ACTIVE: &str = "pr_summary_active";
/// GRD-FR-MACY: a `combine` request found no run summary to combine.
pub const ERR_NO_RUN_SUMMARIES: &str = "no_run_summaries";
