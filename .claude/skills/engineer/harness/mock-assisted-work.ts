/*
 * The runs of assisted work (AWK-assisted-work.md), for UI auditing only.
 *
 * - `g-wait-checks` waits for checks, with assistance on and one attempt used.
 * - `g-wait-fix` waits while the agent fixes a failed check.
 * - `g-wait-updated` waits for checks after the application updated its branch.
 * - `g-wait-off` waits with assistance off for the project.
 * - `g-wait-author` waits because a check was cancelled, after GitHub gave no answer.
 * - `g-wait-unread` waits with checks that the token cannot read.
 * - `g-wait-limit` rests in `awaiting_author` because its attempts are spent.
 *
 * With `?noGithubToken` the setting states why it is unavailable (AWK-FR-KRNE).
 */

const AT = "2026-09-06T12:00:00Z";

function pullRequest(number: number, head: string) {
  return {
    number,
    url: `https://github.com/demo/acme/pull/${number}`,
    state: "open",
    head,
    base: "main",
    createdAt: AT,
    stateCheckedAt: AT,
  };
}

function seed(makeStreamRun: (over: any) => any, id: string, name: string, over: any) {
  return makeStreamRun({
    id,
    draftId: `d-${id}`,
    state: "waiting",
    targetBranch: "main",
    input: {
      draftId: `d-${id}`,
      draftName: name,
      prompt: `${name}.`,
      promptChecksum: `sha-${id}`,
      capturedAt: AT,
    },
    observability: {
      observabilityVersion: 1,
      currentStage: "done",
      stageCondition: "complete",
      stageHistory: [],
      passes: [],
    },
    ...over,
  });
}

function assist(over: any) {
  return {
    attemptsUsed: 1,
    attemptLimit: 3,
    mode: "on",
    waitReason: "waits_for_checks",
    lastAction: { kind: "pushed", at: AT },
    stopped: false,
    attempt: null,
    ...over,
  };
}

export function assistedWorkSeeds(makeStreamRun: (over: any) => any) {
  return [
    seed(makeStreamRun, "g-wait-checks", "Keep the scroll position", {
      pullRequest: pullRequest(241, "synthesis-work/stream/scroll"),
      assist: assist({}),
    }),
    seed(makeStreamRun, "g-wait-fix", "Repair the settings parser", {
      pullRequest: pullRequest(242, "synthesis-work/stream/parser"),
      assist: assist({
        attemptsUsed: 2,
        waitReason: "agent_fixing_check",
        lastAction: { kind: "attempt_started", at: AT },
        attempt: { triggers: [{ kind: "failed_check" }] },
      }),
    }),
    seed(makeStreamRun, "g-wait-updated", "Show the branch age", {
      pullRequest: pullRequest(247, "synthesis-work/stream/age"),
      assist: assist({ attemptsUsed: 0, lastAction: { kind: "branch_updated", at: AT } }),
    }),
    seed(makeStreamRun, "g-wait-off", "Split the logging module", {
      pullRequest: pullRequest(243, "synthesis-work/stream/logging"),
      assist: assist({
        attemptsUsed: 0,
        mode: "off",
        waitReason: "check_failed",
        lastAction: null,
      }),
    }),
    seed(makeStreamRun, "g-wait-author", "Sort the project list", {
      pullRequest: pullRequest(245, "synthesis-work/stream/sort"),
      assist: assist({
        attemptsUsed: 0,
        waitReason: "check_needs_author",
        lastAction: { kind: "postponed", at: AT },
      }),
    }),
    seed(makeStreamRun, "g-wait-unread", "Name the export folder", {
      pullRequest: pullRequest(246, "synthesis-work/stream/export"),
      assist: assist({ attemptsUsed: 0, waitReason: "checks_unreadable", lastAction: null }),
    }),
    seed(makeStreamRun, "g-wait-limit", "Move the worktree cleanup", {
      state: "awaiting_author",
      rest: { reason: "assist_attempt_limit", at: AT },
      pullRequest: pullRequest(244, "synthesis-work/stream/cleanup"),
      assist: assist({ attemptsUsed: 3, waitReason: null }),
    }),
  ];
}

/** AWK-FR-XNAG: stop or resume assistance of one run. */
export function setAssistanceStopped(run: any, stopped: boolean) {
  run.assist = {
    ...run.assist,
    stopped,
    mode: stopped ? "stopped" : "on",
    attempt: null,
    lastAction: stopped ? { kind: "stopped", at: AT } : run.assist?.lastAction ?? null,
    waitReason: stopped ? "check_failed" : "waits_for_checks",
  };
}
