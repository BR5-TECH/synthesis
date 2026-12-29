/**
 * The pure rules a drift run is rendered from
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-YREV,
 * `../../../specifications/core/GRD-graduation.md` GRD-FR-VVZH, GRD-FR-DWAQ).
 */

import { describe, expect, it } from "vitest";

import { makeDriftRun, makeQueue, makeRun } from "../../test/graduationFixtures";
import { raiseStatement } from "./escalations";
import {
  actionsFor,
  canRestart,
  conditionSentence,
  discardStatement,
  hasPullRequestEnd,
  holdsItsQueue,
  isDriftRun,
  iterationLabel,
  offersPlaceActions,
  outcomeStatement,
  provenanceLine,
  runQueueKey,
  runsRemovedByDiscard,
  runTitle,
  stageDescriptorsFor,
} from ".";

describe("a drift run", () => {
  it("GRU-FR-YREV, GRD-FR-VVZH: it has the start of its request as the title, a queue of its own, and three stages", () => {
    const run = makeDriftRun("d1");
    expect([isDriftRun(run), isDriftRun(makeRun("r1"))]).toEqual([true, false]);
    expect(runTitle(run)).toBe("Is the end of a run still true?");
    expect(runQueueKey(run)).toBe("drift");
    expect(stageDescriptorsFor(run).map((stage) => stage.label)).toEqual([
      "Queued",
      "Comparing",
      "Done",
    ]);
    expect(iterationLabel(run)).toBeNull();
    expect(provenanceLine(run, false)).toMatch(/^Compares the HLD/);
    expect(offersPlaceActions(makeDriftRun("d1", "failed"))).toBe(false);
    expect(hasPullRequestEnd(makeDriftRun("d1", "completed"))).toBe(false);
  });

  it.each([
    ["the scope step", { part: 0, parts: 0 }, "Comparing"],
    ["a part", { part: 3, parts: 14 }, "Comparing · part 3 of 14"],
  ])("GRU-FR-YREV: the condition line in %s", (_name, drift, words) => {
    expect(conditionSentence(makeDriftRun("d1", "working", { drift }))).toBe(words);
  });

  it("GRD-FR-DWAQ, GRU-FR-YREV: it offers Pause, Continue, and Discard, and no Restart and no Revert", () => {
    const offered = (state: Parameters<typeof makeDriftRun>[1]) =>
      actionsFor(makeDriftRun("d1", state, { commits: ["abc"] }));
    expect(offered("queued")).toEqual(["discard"]);
    expect(offered("working")).toEqual(["pause", "discard"]);
    expect(offered("interrupted")).toEqual(["continue", "discard"]);
    expect(offered("discarded")).toEqual([]);
    expect(offered("completed")).toEqual([]);
    expect(canRestart(makeDriftRun("d1", "discarded"))).toBe(false);
    expect(holdsItsQueue(makeDriftRun("d1", "failed", { dispatched: true }))).toBe(false);
  });

  it("GRU-FR-NHQE, DCC-FR-LSPZ: a discard removes no other check of the queue", () => {
    const works = makeDriftRun("d1", "working");
    expect(runsRemovedByDiscard(makeQueue([works, makeDriftRun("d2", "queued")]), works)).toEqual([]);
  });

  it("GRU-FR-YREV: no state says that the run made a commit", () => {
    const done = makeDriftRun("d1", "completed");
    expect(raiseStatement(done)).toBe("“Is the end of a run still true?” ended.");
    expect(outcomeStatement(done)).toMatch(/No file was changed/);
    expect(discardStatement(makeDriftRun("d1", "working"))).toMatch(/differences/);
    const failure = { code: "x", message: "Not possible.", retryable: false };
    expect(outcomeStatement(makeDriftRun("d1", "failed", { failure }))).toBe("Not possible.");
  });
});
