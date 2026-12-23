/**
 * What the surfaces say about assisted work
 * (`../../../specifications/core/AWK-assisted-work.md`,
 * `../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-PWAT,
 * GRU-FR-FUXL, GRU-FR-CMXR). Pure functions of a run.
 */

import type {
  AssistActionKind,
  AssistMode,
  AssistRestReason,
  AssistTriggerKind,
  AssistWaitReason,
  GraduationRun,
} from "../../types";

const WAIT_WORDS: Record<AssistWaitReason, string> = {
  creating_pull_request: "making the pull request",
  waits_for_agent: "waits for an agent",
  agent_fixing_check: "agent fixing a failed check",
  agent_fixing_conflict: "agent resolving a merge conflict",
  agent_updating_branch: "agent updating the branch",
  check_failed: "a check failed",
  has_conflict: "the pull request has a merge conflict",
  changes_requested: "a reviewer asks for changes",
  check_needs_author: "a check was cancelled or needs your approval",
  checks_unreadable: "GitHub does not let the token read the checks",
  branch_behind: "the branch must be updated before the merge",
  waits_for_checks: "waits for checks",
  waits_for_review: "waits for review",
  waits_for_merge: "waits for the merge",
};

const ACTION_WORDS: Record<AssistActionKind, string> = {
  attempt_started: "an attempt started",
  pushed: "the agent pushed a commit",
  push_refused: "the push was refused",
  no_change: "the agent changed nothing",
  branch_updated: "the branch was brought up to date with its target",
  author_pushed: "you pushed to the branch",
  stopped: "assistance stopped",
  postponed: "the attempt was put off, and starts again later",
};

const TRIGGER_WORDS: Record<AssistTriggerKind, string> = {
  failed_check: "a failed check",
  conflict: "a merge conflict",
  base_moved: "a moved target branch",
};

const REST_HEADLINES: Record<AssistRestReason, string> = {
  assist_attempt_limit:
    "Assisted work used all its attempts · Continue grants a new set",
  assist_repeated_failure:
    "Assisted work changed nothing, so the same failure stands",
  assist_stream_dirty:
    "The work stream holds uncommitted work, so assisted work stopped",
};

/** GRU-FR-PWAT: why the run waits, in words. */
export function waitReasonWords(reason: AssistWaitReason): string {
  return WAIT_WORDS[reason];
}

/** NTF-FR-KSAW: what started the current attempt, in words. */
export function attemptTriggerWords(run: GraduationRun): string {
  const kinds = new Set(run.assist?.attempt?.triggers.map((t) => t.kind) ?? []);
  return [...kinds].map((kind) => TRIGGER_WORDS[kind]).join(" and ");
}

/** GRU-FR-PWAT: the attempts used, against the limit. */
export function attemptsWords(used: number, limit: number): string {
  return `${used} of ${limit} ${limit === 1 ? "attempt" : "attempts"} used`;
}

/** GRU-FR-PWAT: the last action, in words. */
export function lastActionWords(kind: AssistActionKind): string {
  return ACTION_WORDS[kind];
}

/** GRU-FR-FUXL: why no agent acts, or null where one can. */
export function noAgentWords(mode: AssistMode): string | null {
  switch (mode) {
    case "on":
      return null;
    case "off":
      return "Assistance is off for this project, so no agent acts.";
    case "stopped":
      return "Assistance is stopped for this run, so no agent acts.";
    case "unavailable":
      return "Assistance is unavailable, so no agent acts.";
  }
}

/** GRU-FR-CMXR: the headline of a run at rest on assisted work, or null. */
export function assistRestHeadline(run: GraduationRun): string | null {
  if (run.state !== "awaiting_author") return null;
  const reason = run.rest?.reason;
  return reason && reason in REST_HEADLINES
    ? REST_HEADLINES[reason as AssistRestReason]
    : null;
}

/** GRU-FR-KTBD: whether the run holds an `open` pull request. */
export function holdsOpenPullRequest(run: GraduationRun): boolean {
  return run.pullRequest?.state === "open";
}
