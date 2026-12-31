/**
 * What a stream run says about its pull request
 * (`../../../specifications/core/RPR-run-pull-request.md`,
 * `../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-KWNI,
 * GRU-FR-DLMZ, GRU-FR-RSNM, `../../../specifications/ui/GRH-graduation-history.md`
 * GRH-FR-NWBA, `../../../specifications/ui/WSS-work-stream-selector.md`
 * WSS-FR-PLYQ, WSS-FR-PXYB).
 *
 * Pure functions of a run, and of the answer of `get_run_pull_request`. Every
 * sentence is one the Runs section, the rail and the stream selector share, so
 * the three say the same thing about the same state.
 */

import type { GraduationRun } from "../../types/graduation";
import type {
  PullRequestNote,
  RunPullRequest,
  RunPullRequestState,
} from "../../types/runPullRequest";
import { isTasklessRun } from "./drift";
import { changeRunPhase } from "./openspecRuns";

/**
 * RPR-FR-SOHA: whether the run has a pull request end. A run with no stream, a
 * pull run, a rework run, a PR summary run and a drift run have none (GRU-FR-UUPT).
 */
export function hasPullRequestEnd(run: GraduationRun): boolean {
  if (!run.streamId) return false;
  if (run.merge || isTasklessRun(run)) return false;
  return changeRunPhase(run) !== "rework";
}

/** GRU-FR-KWNI: the target branch line of a stream run. */
export function targetBranchLine(targetBranch: string): string {
  return `Pull request target: ${targetBranch}`;
}

/** WSS-FR-PLYQ: the state of a pull request, in words. */
export function pullRequestStateWords(state: RunPullRequestState): string {
  switch (state) {
    case "open":
      return "open";
    case "merged":
      return "merged";
    case "closed":
      return "closed without a merge";
  }
}

/** GRU-FR-DLMZ: the pull request line of a run. */
export function pullRequestLine(pullRequest: RunPullRequest): string {
  return `Pull request #${pullRequest.number} is ${pullRequestStateWords(pullRequest.state)}`;
}

/**
 * WSS-FR-PLYQ: the pull request line of a stream row. It names the target only
 * where that is not the stream's base branch; the caller then gives it.
 */
export function pullRequestRowLine(pullRequest: RunPullRequest, target: string | null): string {
  if (target === null) return pullRequestLine(pullRequest);
  return `Pull request #${pullRequest.number} to ${target} is ${pullRequestStateWords(pullRequest.state)}`;
}

/**
 * GRU-FR-MJKP / WSS-FR-PWJM / WSS-FR-KUHU: what the application does next with
 * the stream. Null for an open pull request, which asks nothing yet.
 */
export function pullRequestAfterword(state: RunPullRequestState): string | null {
  switch (state) {
    case "open":
      return null;
    case "merged":
      return "The application removes the stream.";
    case "closed":
      return "The stream stays.";
  }
}

const NOTES: Record<PullRequestNote, true> = {
  no_remote: true,
  not_github: true,
  no_token: true,
  push_failed: true,
  create_failed: true,
  github_app_failed: true,
  archive_refused: true,
};

/** Whether `text` is the typed code of a note. */
export function isPullRequestNote(text: string): text is PullRequestNote {
  return Object.keys(NOTES).includes(text);
}

/** WSS-FR-PXYB: why a run made no pull request, in the words the selector and Runs share. */
export function pullRequestNoteReason(note: PullRequestNote): string {
  switch (note) {
    case "no_remote":
      return "the project has no remote";
    case "not_github":
      return "the remote is not on GitHub";
    case "no_token":
      return "no GitHub token is set";
    case "push_failed":
      return "the push failed";
    case "create_failed":
      return "GitHub refused the pull request";
    case "github_app_failed":
      return "the GitHub App could not act";
    case "archive_refused":
      return "the OpenSpec archive was refused";
  }
}

/** GRU-FR-RSNM: the push-only line of a run. */
export function pushOnlyLine(note: PullRequestNote): string {
  return `No pull request was made: ${pullRequestNoteReason(note)}.`;
}

/** WSS-FR-PXYB: the push-only line of a stream row, on the terms of `pullRequestRowLine`. */
export function pushOnlyRowLine(note: PullRequestNote, target: string | null): string {
  const what = target === null ? "No pull request" : `No pull request to ${target}`;
  return `${what}: ${pullRequestNoteReason(note)}`;
}

/**
 * GRH-FR-NWBA: what the rail row of a `completed` or `waiting` stream run says
 * about its pull request, from the run itself. Null for a run with no pull
 * request end, and for a run in another state.
 */
export function railPullRequestWords(run: GraduationRun): string | null {
  if ((run.state !== "completed" && run.state !== "waiting") || !hasPullRequestEnd(run)) {
    return null;
  }
  if (run.pullRequest) {
    return `Pull request #${run.pullRequest.number} ${pullRequestStateWords(run.pullRequest.state)}`;
  }
  if (run.prNote) return "No pull request made";
  return null;
}
