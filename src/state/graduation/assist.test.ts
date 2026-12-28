import { describe, expect, it } from "vitest";

import { assistWords } from "../../components/Factory/tabs/mgdModel";
import { makeRun } from "../../test/graduationFixtures";
import type { RunAssist, RunPullRequest } from "../../types";
import { lastActionWords } from "./assist";
import { raiseEntry, raisesForRun, raiseStatement } from "./escalations";
import { actionsFor, stateLabel } from "./runState";
import { conditionSentence } from "./stages";

const open: RunPullRequest = {
  number: 7,
  url: "https://github.com/acme/platform/pull/7",
  head: "synthesis-work/stream/editor-work",
  base: "main",
  state: "open",
  stateCheckedAt: "2026-09-06T09:00:00Z",
  createdAt: "2026-09-06T09:00:00Z",
};

function assist(over: Partial<RunAssist> = {}): RunAssist {
  return {
    attemptsUsed: 1,
    attemptLimit: 3,
    mode: "on",
    waitReason: "waits_for_checks",
    lastAction: null,
    stopped: false,
    ...over,
  };
}

const attempt = { triggers: [{ kind: "failed_check" as const }] };
const started = { kind: "attempt_started" as const, at: "2026-09-06T09:05:00Z" };
const rest = (reason: "assist_attempt_limit" | "assist_repeated_failure") => ({
  reason,
  at: "2026-09-06T09:05:00Z",
});

describe("a waiting run and its assisted work", () => {
  it("GRU-FR-HNQE, GRU-FR-KTBD, GRU-FR-CMXR: a run with an open pull request offers no discard, and stops or resumes assistance once its work is done", () => {
    const cases = [
      [makeRun("r", "waiting", { pullRequest: open }), ["refresh-pr", "send-back", "stop-assistance"]],
      [makeRun("r", "waiting"), []],
      [
        makeRun("r", "waiting", { pullRequest: open, assist: assist({ stopped: true }) }),
        ["refresh-pr", "send-back", "resume-assistance"],
      ],
      [
        makeRun("r", "awaiting_author", { pullRequest: open, rest: rest("assist_attempt_limit") }),
        ["continue", "refresh-pr", "stop-assistance"],
      ],
      [
        makeRun("r", "working", { pullRequest: open, assist: assist({ attempt }) }),
        ["pause", "refresh-pr", "stop-assistance"],
      ],
    ] as const;
    for (const [run, actions] of cases) {
      const offered = actionsFor(run).filter((action) => action !== "open-draft");
      expect(offered, `${run.state} ${run.assist?.stopped}`).toEqual(actions);
    }
  });

  it("GRU-FR-HNQE, GRU-FR-PWAT, GRU-FR-CMXR: the label and the headline say in words why the run waits or rests", () => {
    expect(stateLabel("waiting")).toBe("Waiting");
    expect(conditionSentence(makeRun("r", "waiting"))).toBe("Waiting for the pull request");
    expect(conditionSentence(makeRun("r", "waiting", { assist: assist() }))).toBe("Waits for checks");
    // AWK-FR-EABR, AWK-FR-ABAJ
    const words = (waitReason: RunAssist["waitReason"]) =>
      conditionSentence(makeRun("r", "waiting", { assist: assist({ waitReason }) }));
    expect(words("check_needs_author")).toBe("A check was cancelled or needs your approval");
    expect(words("checks_unreadable")).toBe("GitHub does not let the token read the checks");
    // AWK-FR-VKTD: no agent acted.
    expect(lastActionWords("branch_updated")).not.toContain("agent");
    const limit = makeRun("r", "awaiting_author", { rest: rest("assist_attempt_limit") });
    expect(conditionSentence(limit)).toContain("Continue grants a new set");
  });

  it("MGD-FR-XKAW: the merge decision bar says why the run waits and the attempts, while it waits or works on an attempt", () => {
    const words = "Assisted work: waits for checks · 1 of 3 attempts used";
    expect(assistWords(makeRun("r", "waiting", { assist: assist() }))).toBe(words);
    expect(assistWords(makeRun("r", "working", { assist: assist({ attempt }) }))).toBe(words);
    expect(assistWords(makeRun("r", "completed", { assist: assist() }))).toBeNull();
  });

  it("NTF-FR-KSAW, NTF-FR-MERG: a run raises once for its work, once for each attempt, and once for the merge", () => {
    const first = makeRun("r", "waiting", { pullRequest: open, assist: assist() });
    const queued = makeRun("r", "queued", {
      pullRequest: open,
      assist: assist({ attempt, lastAction: started }),
    });
    const working = { ...queued, state: "working" as const };
    const back = makeRun("r", "waiting", {
      pullRequest: open,
      assist: assist({ lastAction: { kind: "pushed", at: "2026-09-06T09:09:00Z" } }),
    });
    const merged = makeRun("r", "completed", { pullRequest: { ...open, state: "merged" } });

    expect([first, queued, back, merged].map(raisesForRun)).toEqual([true, true, false, true]);
    expect(raiseEntry(working)).toBe(raiseEntry(queued));
    // AWK-FR-VKTD: a moved target raises only once an agent works on it.
    const moved = { kind: "base_moved" as const };
    const cases = [
      ["waits_for_agent", [moved], false],
      ["branch_behind", [moved], false],
      ["agent_updating_branch", [moved], true],
      ["waits_for_agent", [{ kind: "conflict" as const }, moved], true],
    ] as const;
    for (const [waitReason, triggers, raises] of cases) {
      const over = { attempt: { triggers: [...triggers] }, lastAction: started, waitReason };
      expect(raisesForRun({ ...queued, assist: assist(over) }), waitReason).toBe(raises);
    }
    expect(raiseStatement(queued)).toBe("An agent started on the pull request of “Run r”: a failed check.");
    expect(raiseStatement(merged)).toBe("Pull request #7 of “Run r” is merged.");
    const stopped = makeRun("r", "awaiting_author", { rest: rest("assist_repeated_failure") });
    expect(raiseStatement(stopped)).toContain("needs you");
  });
});
