/**
 * The words the graduation surfaces render
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-MRPE).
 */

import type { GraduationRun, ReviewSeverity } from "../../types/graduation";
import { MERGE_BRANCH_GONE_STATEMENT } from "./merge";
import { planContinueRefusal, planRestOf } from "./planRest";
import { shortForm, toOpenSpecFailure } from "../openspec/failureNotice";

/**
 * GSD-FR-BXKR: the sentence a start or a merge refused for a missing Docker
 * socket is rendered as. It names the path the refusal carries and the action
 * the author must take.
 */
export function dockerSocketUnavailableMessage(path: string | null): string {
  const where = path ? `at ${path}` : "at the configured path";
  return `The Docker socket is not available ${where}. Start Docker or restore the socket at that path, or correct the Docker-in-Docker socket path in Project settings, in the Docker section. Then start the run again.`;
}

/**
 * GRU-FR-BPNJ: the words of a refused Continue of a run at a plan rest. A
 * code that is no plan refusal keeps the words of every other run.
 */
export function planContinueMessage(raw: string): string {
  const [code, detail] = splitTyped(raw);
  return planContinueRefusal(code, detail) ?? graduationErrorMessage(raw);
}

/**
 * GRU-FR-BPNJ: the words of a refused Continue of `run`. Only a run at a plan
 * rest gets the plan words; every other run keeps the words of
 * `graduationErrorMessage`.
 */
export function continueRefusalMessage(run: GraduationRun, raw: string): string {
  return planRestOf(run) ? planContinueMessage(raw) : graduationErrorMessage(raw);
}

/**
 * GRU-FR-XQVG: the one line a typed refusal is rendered as, against the run it
 * is about.
 *
 * A code the surface does not know is rendered as itself rather than dropped:
 * a refusal nobody can read is still a refusal the author must see.
 */
export function graduationErrorMessage(error: string): string {
  const [code, detail] = splitTyped(error);
  switch (code) {
    case "no_project_open":
      return "No project is open.";
    case "draft_not_found":
      return "That change is not there any more.";
    case "draft_not_single_file":
      return "That change is not a single prompt file.";
    case "draft_locked_by_graduation":
      return "A run already holds this change.";
    case "unknown_stream":
      return "That work stream is not there any more.";
    case "run_state_not_permitted":
      return detail
        ? `That is not something a run in “${detail}” can do.`
        : "That is not something this run can do now.";
    case "blank_instruction":
      return "Write what is wrong.";
    // FOR-FR-KDSM: the refusals of the Factory for a run of its own.
    case "running":
      return "A run already works on this task.";
    case "paused":
      return "The Factory is paused. Resume it, then send the work back.";
    case "cost_gate":
      return "The cost limit of the Factory is reached. Answer it on the Dashboard, then send the work back.";
    case "unknown_run":
      return "That run is not there any more.";
    case "queue_position_stale":
      return "The queue moved while you were looking at it. It has been re-read.";
    case "queue_position_out_of_range":
      return "That position is not one of the queue's.";
    case "run_archived":
      return "A run you have filed away is not one you are arranging.";
    case "run_not_revertable":
      return "This run committed nothing, so there is nothing to revert.";
    // GRU-FR-KUFH: the refusals of a revert. Each but `revert_restore_failed`
    // says that nothing was reverted.
    case "revert_worktree_dirty":
      return "The worktree holds uncommitted work in files this revert changes, so nothing was reverted. Commit or discard that work, then revert again.";
    case "revert_index_held":
      return "Another Git operation holds the worktree, so nothing was reverted. Wait for it to end, then revert again.";
    case "revert_conflict":
      return detail
        ? `Commit ${detail} does not revert cleanly against the branch as it is now, so nothing was reverted.`
        : "A commit of this run does not revert cleanly against the branch as it is now, so nothing was reverted.";
    case "revert_restore_failed":
      return "The revert stopped part of the way, and some files it changed could not be put back. Look at the worktree before you continue.";
    case "vendor_image_unconfigured":
      return "This project has no agent image configured for the active agent.";
    case "vendor_image_invalid":
      return "This project's agent image cannot carry a run.";
    case "vendor_execution_unsupported":
      return "The active agent cannot be executed in a container.";
    case "docker_backend_unverified":
      return "Docker is not ready for the agents. Open Settings, Docker section, and select Verify. Then start again.";
    case "docker_socket_unavailable":
      return dockerSocketUnavailableMessage(detail);
    // GSU-FR-SQRC / DVC-FR-ETQN: the five refusals of a dev container.
    case "devcontainer_config_missing":
      return "This project selects no devcontainer.json. Choose one in Project settings, in the Docker section.";
    case "devcontainer_config_invalid":
      return "This project's devcontainer.json is not valid JSON with comments. Correct the file, then start again.";
    case "devcontainer_cli_missing":
      return "The dev container CLI is not verified. Verify it in Global settings, in the Docker section.";
    case "docker_cli_required":
      return "No Docker CLI was found. The dev container CLI needs one. Set it in Global settings, in the Docker section.";
    case "devcontainer_agent_cli_missing":
      return "The dev container does not hold the active agent's CLI. Add it in Project settings, in the Docker section, and build again.";
    case "stream_busy":
      return "A run holds that work stream.";
    case "stream_dirty":
      return detail
        ? `The work stream holds uncommitted work: ${detail}`
        : "The work stream holds uncommitted work.";
    case "base_dirty":
      return detail
        ? `The branch this stream merges into holds uncommitted work: ${detail}`
        : "The branch this stream merges into holds uncommitted work.";
    case "stream_missing":
      return "That work stream's working copy is not there.";
    case "base_not_checked_out":
      return "No worktree has that stream's base branch checked out.";
    case "stream_unmerged":
      return detail
        ? `That stream holds ${detail} commits its base branch does not.`
        : "That stream holds commits its base branch does not.";
    case "pull_request_not_applicable":
      // RPR-FR-TPMQ: the run has no pull request end, or holds a pull request already.
      return "This run has no pull request to create. It is not a completed stream run, or it holds an open or merged pull request already.";
    case "stream_has_runs":
      return "That stream still has runs that have not ended.";
    case "worktree_identity_changed":
      return "The checkout this was for is no longer the one you are in. Nothing was written.";
    case "direct_worktree_detached":
      return "The active worktree is not on a branch, so a run has no branch to work on.";
    case "target_branch_required":
      // RPR-FR-TRNZ / GSD-FR-RRBM: no branch is checked out, so no pull request target.
      return "The active worktree is not on a branch, so the pull request has no target branch. Check a branch out, then start again. No run was created.";
    case "direct_branch_changed":
      return "The active worktree is on a different branch from the one you confirmed. Nothing was started.";
    case "direct_worktree_dirty":
      return detail
        ? `The active worktree holds uncommitted work: ${detail}. Commit or discard it, then implement again.`
        : "The active worktree holds uncommitted work. Commit or discard it, then implement again.";
    case "direct_worktree_missing":
      return "The worktree this run works in is not there.";
    case "direct_target_changed":
      return "The worktree is no longer on the branch this run was started on, so nothing was committed.";
    case "not_a_git_repository":
      return "This project is not in a Git repository, so it has no worktree to work in.";
    case "merge_branch_moved":
      // GRU-FR-QMWX: the short form of the failure, where no run is at hand.
      return MERGE_BRANCH_GONE_STATEMENT;
    // GSU-FR-CZEP / GSU-FR-UIDE: the refusals of a propose start that are
    // not OpenSpec failures. An OpenSpec failure takes the sentence of its
    // notice (OFN-FR-RNWG), below.
    case "invalid_change_name":
      return "That is not a valid OpenSpec change name.";
    case "openspec_change_exists":
      return "An OpenSpec change of that name is already on that stream, or a run is proposing it.";
    case "direct graduation active":
      return "An implementation run is working in the active worktree. Switching waits until the run ends.";
    default:
      // OFN-FR-QZEC: an OpenSpec failure in a typed string reads as the
      // short form of its notice.
      return shortForm(toOpenSpecFailure(error)) ?? error;
  }
}

/**
 * A typed refusal is `code` or `code: detail`.
 *
 * An `Error` stringifies with an `Error:` prefix, so it is unwrapped first:
 * a refusal that arrived wrapped is the same refusal.
 */
export function splitTyped(error: string): [string, string | null] {
  const raw = error.startsWith("Error: ") ? error.slice(7) : error;
  const at = raw.indexOf(":");
  if (at === -1) return [raw.trim(), null];
  return [raw.slice(0, at).trim(), raw.slice(at + 1).trim() || null];
}

/**
 * The two checkouts a `worktree_identity_changed` refusal names.
 *
 * The refusal carries them so a surface can say which checkout the act was for
 * and which one the author is in — a message that named neither would leave
 * them to work it out.
 */
export function worktreeIdentityChanged(
  error: unknown,
): { expected: string; active: string } | null {
  const raw = error instanceof Error ? error.message : String(error ?? "");
  // The refusal is `code: detail`, and the detail is the payload. An `Error`
  // wrapper and a bare string carry the same one.
  const [, detail] = splitTyped(raw);
  if (!detail) return null;
  try {
    const parsed = JSON.parse(detail) as { expected?: string; active?: string };
    if (typeof parsed.expected === "string" && typeof parsed.active === "string") {
      return { expected: parsed.expected, active: parsed.active };
    }
  } catch {
    // Not a JSON payload: the refusal carries the code alone, and the caller
    // renders the sentence that names no path.
  }
  return null;
}

/** GRU-FR-QYEE: the typed failure that ended a run. */
export function failureLabel(run: GraduationRun): string | null {
  if (run.state !== "failed") return null;
  return run.failure ? graduationErrorMessage(run.failure.code) : "The run failed.";
}

/** GRU-FR-RRNN: the mark a changed path carries. */
export function entryMark(path: string, changed: string[]): "+" | "~" {
  return changed.includes(path) ? "~" : "+";
}

/** How a finding's severity reads. */
export function severityLabel(severity: ReviewSeverity): string {
  switch (severity) {
    case "critical":
      return "Critical";
    case "major":
      return "Major";
    case "minor":
      return "Minor";
  }
}
