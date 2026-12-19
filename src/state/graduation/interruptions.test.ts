/**
 * What an interrupted run says about its stop, wherever it says it
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-BHJO,
 * GRU-FR-BLSS, GRU-FR-FJZD, and `NTF-notifications.md` NTF-FR-24).
 */

import { describe, expect, it } from "vitest";

import { makeMergeRun, makeRun } from "../../test/graduationFixtures";
import type { GraduationInterruptionReason } from "../../types/graduation";
import { raiseLevel, raiseStatement, raisesForRun, sandboxFailureCause } from "./escalations";
import { conditionSentence, interruptionCause, isFailureStop } from "./stages";

function interrupted(reason: GraduationInterruptionReason) {
  return makeRun("r1", "interrupted", {
    interruption: {
      reason,
      detail: "What the backend said.",
      at: "2026-10-03T22:02:36Z",
    },
  });
}

const FAILURES: GraduationInterruptionReason[] = [
  "execution_timeout",
  "agent_exited",
  "agent_terminated",
  "unreadable_answer",
  "launch_failed",
  "exchange_failed",
  "log_persistence_failed",
  "execution_abandoned",
  "retryable_failure",
];
const DELIBERATE: GraduationInterruptionReason[] = [
  "author_pause",
  "application_shutdown",
  "project_changed",
];

describe("the headline of an interrupted run", () => {
  it.each([
    ["execution_timeout", "Stopped — the turn reached its time limit"],
    ["agent_exited", "Stopped — the agent process exited"],
    ["agent_terminated", "Stopped — the agent process was terminated"],
    ["unreadable_answer", "Stopped — the agent's answer could not be read"],
    ["launch_failed", "Stopped — the agent turn could not start"],
    ["exchange_failed", "Stopped — the exchange branch failed"],
    ["retryable_failure", "Stopped — the cause was not recorded"],
    ["log_persistence_failed", "Stopped — its log could not be written"],
    ["execution_abandoned", "Stopped — the application closed while it was working"],
    ["author_pause", "Paused — waiting for Resume"],
    ["application_shutdown", "Stopped when the application closed"],
    ["project_changed", "Stopped when the project changed"],
  ] as [GraduationInterruptionReason, string][])(
    "GRU-FR-BHJO: %s names its own cause",
    (reason, headline) => {
      expect(conditionSentence(interrupted(reason))).toBe(headline);
    },
  );

  it("GRD-FR-PUXO, GBX-FR-BFVX: an exchange failure after the turn is a failure stop with its own cause", () => {
    expect(interruptionCause("exchange_failed")).toBe("the exchange branch failed");
    expect(isFailureStop("exchange_failed")).toBe(true);
  });

  it("GRU-FR-BHJO: no two reasons share a headline", () => {
    const headlines = [...FAILURES, ...DELIBERATE].map((reason) =>
      conditionSentence(interrupted(reason)),
    );
    expect(new Set(headlines).size).toBe(headlines.length);
  });

  it("GRU-FR-BHJO: a run with no recorded interruption still says it waits for Continue", () => {
    expect(conditionSentence(makeRun("r1", "interrupted"))).toBe(
      "Stopped — waiting for Continue",
    );
  });
});

describe("the raise of an interrupted run", () => {
  it.each(FAILURES)("GRU-FR-BLSS, NTF-FR-24: a run stopped on %s raises", (reason) => {
    expect(isFailureStop(reason)).toBe(true);
    expect(raisesForRun(interrupted(reason))).toBe(true);
  });

  it.each(DELIBERATE)(
    "GRU-FR-BLSS, NTF-FR-24: a run stopped on %s raises nothing",
    (reason) => {
      expect(isFailureStop(reason)).toBe(false);
      expect(raisesForRun(interrupted(reason))).toBe(false);
    },
  );

  it("GRU-FR-BLSS: an interrupted run with no recorded interruption raises nothing", () => {
    expect(raisesForRun(makeRun("r1", "interrupted"))).toBe(false);
  });

  it("GRU-FR-BLSS: progress still raises nothing", () => {
    expect(raisesForRun(makeRun("r1", "working"))).toBe(false);
    expect(raisesForRun(makeRun("r1", "queued"))).toBe(false);
  });

  it("GRU-FR-FJZD: the raise names the run and the cause its headline states", () => {
    const run = interrupted("execution_timeout");
    expect(raiseStatement(run)).toBe(
      `“${run.input.draftName}” stopped: the turn reached its time limit.`,
    );
  });

  it.each(FAILURES)(
    "GRU-FR-FJZD: the raise for %s names the same cause as the headline",
    (reason) => {
      const run = interrupted(reason);
      const cause = conditionSentence(run).replace(/^Stopped — /, "");
      expect(cause).toBe(interruptionCause(reason));
      expect(raiseStatement(run)).toBe(`“${run.input.draftName}” stopped: ${cause}.`);
    },
  );

  it("GRU-FR-FJZD: an interrupted run with no recorded cause still names the run", () => {
    const run = makeRun("r1", "interrupted");
    expect(raiseStatement(run)).toBe(`“${run.input.draftName}” stopped.`);
  });
});

describe("the level of a run's raise (NTF-FR-24, GRU-FR-BLSS)", () => {
  it("NTF-FR-24, GRU-FR-BLSS: a run that waits on the author or whose publication stopped raises Warn", () => {
    expect(raiseLevel(makeRun("r1", "awaiting_author"))).toBe("Warn");
    expect(raiseLevel(makeRun("r1", "blocked"))).toBe("Warn");
  });

  it("NTF-FR-24, GRU-FR-BLSS: a completed or discarded run raises Info", () => {
    expect(raiseLevel(makeRun("r1", "completed"))).toBe("Info");
    expect(raiseLevel(makeRun("r1", "discarded"))).toBe("Info");
  });

  it("NTF-FR-24, GRU-FR-BLSS: a failed run and a run interrupted on a failure reason raise Error", () => {
    expect(raiseLevel(makeRun("r1", "failed"))).toBe("Error");
    for (const reason of FAILURES) {
      expect(raiseLevel(interrupted(reason))).toBe("Error");
    }
  });
});

describe("a Microsandbox VM that could not start", () => {
  const SANDBOX_DETAIL =
    "The Microsandbox VM could not start: there is not enough memory for the configured RAM. Correct the cause, or choose None in Global settings, in the Isolation section. Then use Continue.";

  function sandboxStop() {
    return makeRun("r1", "interrupted", {
      interruption: { reason: "launch_failed", detail: SANDBOX_DETAIL, at: "2026-10-03T22:02:36Z" },
    });
  }

  it("NTF-FR-BDNY: the raise is an Error that says the sandbox could not start and names the cause", () => {
    const run = sandboxStop();
    expect(raisesForRun(run)).toBe(true);
    expect(raiseLevel(run)).toBe("Error");
    expect(sandboxFailureCause(run)).toBe("there is not enough memory for the configured RAM");
    expect(raiseStatement(run)).toMatch(
      /stopped: the Microsandbox VM could not start — there is not enough memory for the configured RAM\.$/,
    );
  });

  it("NTF-FR-BDNY: a merge run raises the same sentence", () => {
    const run = makeMergeRun("m1", "interrupted", {
      interruption: { reason: "launch_failed", detail: SANDBOX_DETAIL, at: "2026-10-03T22:02:36Z" },
    });
    expect(raiseLevel(run)).toBe("Error");
    expect(raiseStatement(run)).toMatch(/the Microsandbox VM could not start — there is not enough memory/);
  });

  it("GXD-FR-QUCP, GRU-FR-XHDI: the runtime message after the detail does not change the cause the raise names", () => {
    const run = makeRun("r1", "interrupted", {
      interruption: {
        reason: "launch_failed",
        detail:
          "The Microsandbox VM could not start: the sandbox runtime could not load the image. Correct the cause, or choose None in Global settings, in the Isolation section. Then use Continue. The sandbox runtime reported: image error: cache error at /x. Busy.",
        at: "2026-10-03T22:02:36Z",
      },
    });
    expect(sandboxFailureCause(run)).toBe("the sandbox runtime could not load the image");
    const catalog = makeRun("r2", "interrupted", {
      interruption: {
        reason: "launch_failed",
        detail:
          "The Microsandbox VM could not start: the sandbox runtime could not read its own catalog. Correct the cause, or choose None in Global settings, in the Isolation section. Then use Continue. The sandbox runtime reported: image error: database error: (code: 26) file is not a database",
        at: "2026-10-03T22:02:36Z",
      },
    });
    expect(sandboxFailureCause(catalog)).toBe("the sandbox runtime could not read its own catalog");
    expect(raiseStatement(run)).toMatch(
      /stopped: the Microsandbox VM could not start — the sandbox runtime could not load the image\.$/,
    );
  });

  it("NTF-FR-BDNY, GXD-FR-QUCP: a Docker daemon that is not available in the VM is named as the cause", () => {
    const run = makeRun("r1", "interrupted", {
      interruption: {
        reason: "launch_failed",
        detail:
          "The Microsandbox VM could not start: the Docker daemon in the VM is not available. Add dockerd to the project's image, or select No isolation for Docker-in-Docker in Project settings, in the Docker section. Then use Continue. The sandbox runtime reported: dockerd is not in the image (exit 127)",
        at: "2026-11-02T14:02:36Z",
      },
    });
    expect(raiseLevel(run)).toBe("Error");
    expect(sandboxFailureCause(run)).toBe("the Docker daemon in the VM is not available");
    expect(raiseStatement(run)).toMatch(
      /stopped: the Microsandbox VM could not start — the Docker daemon in the VM is not available\.$/,
    );
  });

  it("NTF-FR-BDNY: another launch failure keeps the general cause", () => {
    const run = interrupted("launch_failed");
    expect(sandboxFailureCause(run)).toBeNull();
    expect(raiseStatement(run)).toMatch(/stopped: the agent turn could not start\.$/);
  });
});
