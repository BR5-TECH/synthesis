/**
 * What a run's state means to the author, and what they may do about it
 * (`../../../specifications/ui/GRU-graduation-runs.md`).
 */

import type { GraduationRun, GraduationRunState } from "../../types/graduation";
import { holdsQueue, isAgentWork, isDoneState, isTerminalRun, isWorkDone } from "../../types/graduation";
import { holdsOpenPullRequest } from "./assist";
import { isMergeRun, mergeProvenanceLine } from "./merge";
import { DRIFT_PROVENANCE_LINE, DRIFT_QUEUE_KEY, isDriftRun, isTasklessRun } from "./drift";
import { prSummaryProvenanceLine } from "./prSummary";
import { changeRunPhase, isChangeRun } from "./openspecRuns";
import { hasPullRequestEnd } from "./pullRequest";

export { holdsQueue, isAgentWork, isTerminalRun };

/** GRU-FR-BHJO: the state, in the author's words. */
export function stateLabel(state: GraduationRunState): string {
  switch (state) {
    case "queued":
      return "Queued";
    case "working":
      return "Working";
    case "reviewing":
      return "In review";
    case "proving":
      // GRU-FR-DRXO: the proof step of POD-proof-of-delivery.md.
      return "Proving";
    case "awaiting_author":
      return "Waiting on you";
    case "blocked":
      return "Blocked";
    case "interrupted":
      return "Interrupted";
    case "waiting":
      // GRU-FR-HNQE: the work is done and the pull request is not merged.
      return "Waiting";
    case "completed":
      return "Completed";
    case "discarded":
      return "Discarded";
    case "failed":
      return "Failed";
  }
}

/**
 * GRU-FR-YSTV: the state, in the words of the kind of run it is.
 *
 * A merge run reconciles where a task run works, and a finished one is merged
 * rather than completed.
 */
export function stateLabelOf(run: GraduationRun): string {
  if (isMergeRun(run)) {
    switch (run.state) {
      case "working":
        return "Reconciling";
      case "reviewing":
        return "Reviewing";
      case "completed":
        return "Merged";
      default:
        break;
    }
  }
  return stateLabel(run.state);
}

/** The actions a run's region offers, in the order they are rendered. */
export type RunAction =
  | "open-task"
  | "pause"
  | "continue"
  | "answer"
  | "create-pr"
  | "refresh-pr"
  | "send-back"
  | "stop-assistance"
  | "resume-assistance"
  | "revert"
  | "restart"
  | "discard";

/** The order a run's actions render in, whichever of them it offers. */
const ACTION_ORDER: RunAction[] = [
  "open-task",
  "pause",
  "continue",
  "answer",
  "create-pr",
  "refresh-pr",
  "send-back",
  "stop-assistance",
  "resume-assistance",
  "revert",
  "restart",
  "discard",
];

/**
 * GRU-FR-XQVG / GRU-FR-DVWY / GRU-FR-WDWB: what this run offers now.
 *
 * Every action here is one the backend accepts from that state; a surface that
 * offered more would render a control whose only outcome is a refusal.
 */
export function actionsFor(run: GraduationRun): RunAction[] {
  // GRU-FR-ELFZ: a merge run has no task, so it offers no way to open one.
  const merge = isMergeRun(run);
  // GRU-FR-LJUY, GRU-FR-YREV: a PR summary run and a drift run have no task
  // either, and offer no Restart and no Revert.
  const taskless = merge || isTasklessRun(run);
  // GRU-FR-HABG: an apply run and a rework run have no task either, but
  // they restart and an apply run reverts like a task run.
  const offered = new Set<RunAction>(taskless || isChangeRun(run) ? [] : ["open-task"]);
  switch (run.state) {
    case "queued":
      // GRU-FR-PFBY: a held direct run offers Continue, which offers it a
      // dispatch at once.
      if (run.targetHold) offered.add("continue");
      offered.add("discard");
      break;
    case "working":
    case "reviewing":
    case "proving":
      // GRD-FR-MDQZ: the author's own stop is accepted only while the run is
      // doing agent work. GRU-FR-DRXO: the proof step is agent work too.
      offered.add("pause").add("discard");
      break;
    case "awaiting_author":
      // GRU-FR-XKCB: a run that waits on its questions moves on only by the
      // answers or by a discard (GRD-FR-ZJHD). Continue would run the turn
      // that asked again, without the answers.
      if (run.escalation) offered.add("answer");
      else offered.add("continue");
      offered.add("discard");
      break;
    case "blocked":
    case "interrupted":
      offered.add("continue").add("discard");
      break;
    case "waiting":
      // GRU-FR-HNQE: no Pause, no Continue and no Discard run.
      if (run.pullRequest) offered.add("refresh-pr");
      break;
    case "completed":
      // GRU-FR-QHZO / GRU-FR-DSAJ: a run that holds a pull request offers a
      // refresh, and one that holds none, or whose pull request closed with no
      // merge, offers to create one. A run with no pull request and no note
      // offers neither (GRU-FR-UFPW).
      if (hasPullRequestEnd(run)) {
        if (run.pullRequest) {
          offered.add("refresh-pr");
          if (run.pullRequest.state === "closed") offered.add("create-pr");
        } else if (run.prNote) {
          offered.add("create-pr");
        }
      }
      break;
    case "discarded":
      // GRU-FR-WDWB / GRU-FR-LJUY: a discarded merge run or PR summary run
      // offers no Restart.
      if (!taskless) offered.add("restart");
      break;
    case "failed":
      offered.add("discard");
      break;
  }
  // GRU-FR-KTBD / GRD-FR-EWTN: a run whose pull request is open is not
  // discarded. Once its work is done, the author stops or resumes assistance.
  if (holdsOpenPullRequest(run)) {
    offered.delete("discard");
    if (isWorkDone(run)) {
      // GRU-FR-DSAJ: also a run at rest on assisted work reads its pull request.
      offered.add("refresh-pr");
      offered.add(run.assist?.stopped ? "resume-assistance" : "stop-assistance");
      // GRU-FR-WPZN: as GRD-FR-BWZO accepts it.
      const corrects = !taskless && !isDirectRun(run) && changeRunPhase(run) !== "rework";
      if (corrects && run.streamId && isDoneState(run.state)) offered.add("send-back");
    }
  }
  // GRU-FR-DVWY / GRD-FR-BLCR: revert is offered for every run that made
  // commits, does no agent work, and is not queued — the queue may start a
  // queued run on the reverted branch. A run at rest holds its queue, so
  // nothing starts on the reverted branch while it waits. A record that names
  // no commits made none.
  // GRU-FR-DVWY: a merge run offers none, whatever it published.
  if (
    !taskless &&
    (run.commits ?? []).length > 0 &&
    run.state !== "working" &&
    run.state !== "reviewing" &&
    run.state !== "proving" &&
    run.state !== "queued"
  ) {
    offered.add("revert");
  }
  return ACTION_ORDER.filter((action) => offered.has(action));
}

/** GRD-FR-BSNI: whether this run works directly in a pinned worktree. */
export function isDirectRun(run: GraduationRun): boolean {
  return Boolean(run.directTarget);
}

/**
 * GRD-FR-ZVNO: the key of the queue a run waits in. The stream's id where the
 * run has a stream, else its worktree's path.
 */
export function runQueueKey(run: GraduationRun): string {
  // GRD-FR-HMDW: a PR summary run waits in the queue `pr:<head>`.
  if (run.prSummary) return `pr:${run.prSummary.head}`;
  // GRD-FR-VVZH.
  if (isDriftRun(run)) return DRIFT_QUEUE_KEY;
  if (run.streamId) return run.streamId;
  return run.directTarget ? `worktree:${run.directTarget.worktreePath}` : "";
}

/** GRU-FR-LORX: what the rail and the region name as the run's place. */
export function targetName(run: GraduationRun): string {
  // GRU-FR-WEBM: a PR summary run names its head branch.
  if (run.prSummary) return run.prSummary.head;
  if (isDriftRun(run)) return "Drift check";
  return run.directTarget ? run.directTarget.worktreeName : run.streamName;
}

/** GRU-FR-UKNC: what this run is writing against, in one line. */
export function provenanceLine(run: GraduationRun, streamExists: boolean): string {
  // a merge run names the stream, its branch and the base branch.
  if (run.merge) return mergeProvenanceLine(run);
  // GRU-FR-WEBM: a PR summary run names the head, the base and the mode.
  if (run.prSummary) return prSummaryProvenanceLine(run);
  // GRU-FR-YREV.
  if (isDriftRun(run)) return DRIFT_PROVENANCE_LINE;
  const target = run.directTarget;
  if (target) {
    // GRU-FR-LORX: a direct run on an ordinary worktree names no stream.
    const stream = run.streamId ? ` It is the working copy of the work stream “${run.streamName}”.` : "";
    return `Works directly in the worktree “${target.worktreeName}”, on branch “${target.branch}”.${stream}`;
  }
  if (!streamExists) {
    return `Ran in the work stream “${run.streamName}”, which no longer exists.`;
  }
  return `Work stream “${run.streamName}”.`;
}

/**
 * GRU-FR-PFBY: what a queued direct run says about the branch it waits for.
 *
 * It names the branch the run pinned and the branch the worktree holds now, and
 * says when it starts.
 */
export function targetHoldStatement(run: GraduationRun): string | null {
  const hold = run.targetHold;
  if (!hold || run.state !== "queued") return null;
  const now = hold.actualBranch
    ? `the worktree is on “${hold.actualBranch}”`
    : "the worktree is not on a branch";
  return `Waiting for the branch “${hold.expectedBranch}”: ${now}. The run starts when “${hold.expectedBranch}” is checked out again.`;
}

/** GRU-FR-QYEE: what a completed run committed. */
export function commitSummary(run: GraduationRun): string | null {
  // GRU-FR-JRMA: a merge run states its result instead.
  if (run.merge) return null;
  if (run.commits.length === 0) return null;
  return run.commits.length === 1
    ? `One commit on the ${run.directTarget ? "pinned branch" : "work stream"}.`
    : `${run.commits.length} commits on the ${run.directTarget ? "pinned branch" : "work stream"}.`;
}

/** Whether the section renders this run as still going. */
export function isActive(run: GraduationRun): boolean {
  return !isTerminalRun(run.state);
}
