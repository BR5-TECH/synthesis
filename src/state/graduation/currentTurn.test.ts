/**
 * The turn that a run shows, and its times in words
 * (`../../../specifications/ui/GRU-graduation-runs.md`,
 * `../../../specifications/ui/RTL-run-timeline.md`).
 */
import { describe, expect, it } from "vitest";

import { makeLogs, makeRun } from "../../test/graduationFixtures";
import { currentTurnOf, minutesLabel, turnHasEnded } from "./currentTurn";

describe("the turn that a run shows", () => {
  it("GRU-FR-TBNE, RTL-FR-OWMG: a run that works or reviews shows the turn of its checkpoint's pass", () => {
    const at = (pass: number) => ({ checkpoint: { pass } });
    expect(currentTurnOf(makeRun("r1", "working", at(2)))).toEqual({ phaseId: "working", pass: 2 });
    // The log names the phase of a review turn `review`, not the state's name.
    expect(currentTurnOf(makeRun("r1", "reviewing", at(3)))).toEqual({ phaseId: "review", pass: 3 });
    expect(currentTurnOf(makeRun("r1", "working", at(0)))).toBeNull();
  });

  it("GRU-FR-TBNE: another run shows the last turn that its log names with a pass", () => {
    const logs = makeLogs({
      activity: [
        { phaseId: "queued", pass: null },
        { phaseId: "working", pass: 1 },
        { phaseId: "review", pass: 1 },
        { phaseId: "done", pass: null },
      ],
    });
    expect(currentTurnOf(makeRun("r1", "interrupted", { logs }))).toEqual({
      phaseId: "review",
      pass: 1,
    });
    expect(currentTurnOf(makeRun("r1", "queued"))).toBeNull();
  });

  it("GRU-FR-FHLE: only a run that works or reviews has a turn that goes on", () => {
    expect(turnHasEnded(makeRun("r1", "working"))).toBe(false);
    expect(turnHasEnded(makeRun("r1", "reviewing"))).toBe(false);
    for (const state of ["queued", "proving", "awaiting_author", "interrupted", "completed"] as const) {
      expect(turnHasEnded(makeRun("r1", state))).toBe(true);
    }
  });
});

describe("a span of time in words", () => {
  it("RTL-FR-QHCK, RTL-FR-NTFC: whole minutes, and under one minute says so", () => {
    const minute = 60_000;
    expect(minutesLabel(0, minute - 1)).toBe("under 1 min");
    expect(minutesLabel(0, minute)).toBe("1 min");
    expect(minutesLabel(0, 13 * minute - 1)).toBe("12 min");
    expect(minutesLabel(0, 60 * minute)).toBe("1 h");
    expect(minutesLabel(0, 95 * minute)).toBe("1 h 35 min");
    // The clocks of two machines can differ.
    expect(minutesLabel(minute, 0)).toBe("under 1 min");
  });
});
