import { describe, expect, it } from "vitest";

import { makeLogs, makeRun } from "../../test/graduationFixtures";
import {
  currentTurnOf,
  foldedCount,
  milestoneStateLabel,
  milestonesFromSnapshot,
  minutesLabel,
  nowOfSnapshot,
  turnHasEnded,
} from "./milestones";
import type { Milestone } from "./milestones";

const SINCE = "2026-12-21T10:00:00Z";

/** One snapshot of the milestone tool (MLT-FR-QXAY). */
const snapshot = (items: Array<[string, string]>, now: string | null = null) =>
  JSON.stringify({
    event: "milestones",
    milestones: items.map(([title, status]) => ({ title, status, since: SINCE })),
    now,
  });

describe("the current turn of a run", () => {
  it("GRU-FR-TBNE, GRU-FR-RVEQ: a working or reviewing run is on the phase it is in and the pass of its checkpoint", () => {
    const working = makeRun("r1", "working", { checkpoint: { pass: 2 } as never });
    expect(currentTurnOf(working)).toEqual({ phaseId: "working", pass: 2 });
    const reviewing = makeRun("r1", "reviewing", { checkpoint: { pass: 1 } as never });
    expect(currentTurnOf(reviewing)).toEqual({ phaseId: "reviewing", pass: 1 });
  });

  it("GRU-FR-TBNE, GRU-FR-SXAC: any other run is on the last working or reviewing segment of its activity index", () => {
    const ended = makeRun("r1", "completed", {
      logs: makeLogs({
        activity: [
          { phaseId: "queued", pass: null },
          { phaseId: "working", pass: 1 },
          { phaseId: "reviewing", pass: 1 },
          { phaseId: "working", pass: 2 },
          { phaseId: "reviewing", pass: 2 },
          { phaseId: "done", pass: null },
        ],
      }),
    });
    expect(currentTurnOf(ended)).toEqual({ phaseId: "reviewing", pass: 2 });
    expect(currentTurnOf(makeRun("r2", "queued"))).toBeNull();
  });

  it("GRU-FR-FHLE: only a working or reviewing run is inside its turn", () => {
    expect(turnHasEnded(makeRun("r1", "working"))).toBe(false);
    expect(turnHasEnded(makeRun("r1", "reviewing"))).toBe(false);
    for (const state of ["interrupted", "awaiting_author", "blocked", "completed"] as const) {
      expect(turnHasEnded(makeRun("r1", state))).toBe(true);
    }
  });
});

describe("the states of the milestones", () => {
  it("GRU-FR-NKDU, GRU-FR-ELDK: a summary that is no snapshot, or an empty one, gives no list", () => {
    for (const summary of [
      "",
      "not json",
      "[]",
      JSON.stringify({ event: "plan", milestones: ["A"] }),
      JSON.stringify({ event: "start", index: 1 }),
      snapshot([]),
      JSON.stringify({ event: "milestones", milestones: [{ title: "A", status: "late" }] }),
      JSON.stringify({ event: "milestones", milestones: [{ title: " ", status: "done" }] }),
      JSON.stringify({ event: "milestones", milestones: "A" }),
    ]) {
      expect(milestonesFromSnapshot(summary, false), summary).toBeNull();
    }
  });

  it("GRU-FR-PZGA, GRU-FR-CYDK: a snapshot is the whole list, in its order, with one state each", () => {
    const view = milestonesFromSnapshot(
      snapshot(
        [
          ["A", "done"],
          ["B", "in_progress"],
          ["C", "in_progress"],
          ["D", "skipped"],
          ["E", "pending"],
        ],
        "Doing B",
      ),
      false,
    );
    expect(view?.milestones.map((m) => [m.title, m.state])).toEqual([
      ["A", "done"],
      ["B", "active"],
      ["C", "active"],
      ["D", "skipped"],
      ["E", "pending"],
    ]);
    expect(view?.now).toBe("Doing B");
    expect(view?.milestones[0].sinceMs).toBe(Date.parse(SINCE));
  });

  it("GRU-FR-FHLE: once the turn has ended, each milestone that is neither done nor skipped is unknown", () => {
    const view = milestonesFromSnapshot(
      snapshot([
        ["A", "done"],
        ["B", "in_progress"],
        ["C", "skipped"],
        ["D", "pending"],
      ]),
      true,
    );
    expect(view?.milestones.map((m) => m.state)).toEqual(["done", "unknown", "skipped", "unknown"]);
  });

  it("GRU-FR-NPQY: the `now` of a snapshot, and none where it is blank or absent", () => {
    expect(nowOfSnapshot(snapshot([["A", "pending"]], "Reading"))).toBe("Reading");
    expect(nowOfSnapshot(snapshot([["A", "pending"]], "  "))).toBeNull();
    expect(nowOfSnapshot(snapshot([["A", "pending"]]))).toBeNull();
    expect(nowOfSnapshot("not json")).toBeNull();
  });

  it("GRU-FR-CYDK: each state has its word", () => {
    expect(
      (["pending", "active", "done", "skipped", "unknown"] as const).map(milestoneStateLabel),
    ).toEqual(["Pending", "Active", "Done", "Skipped", "Unknown"]);
  });
});

describe("the times of the list", () => {
  it("GRU-FR-PCRJ, GRU-FR-VZTD: a span is in whole minutes, under one minute says so", () => {
    expect(minutesLabel(0, 59_999)).toBe("under 1 min");
    expect(minutesLabel(0, 60_000)).toBe("1 min");
    expect(minutesLabel(0, 12 * 60_000 + 59_000)).toBe("12 min");
    expect(minutesLabel(0, 60 * 60_000)).toBe("1 h");
    expect(minutesLabel(0, 95 * 60_000)).toBe("1 h 35 min");
    expect(minutesLabel(10_000, 0)).toBe("under 1 min");
  });
});

describe("the fold of a long list", () => {
  const list = (states: Milestone["state"][]): Milestone[] =>
    states.map((state, at) => ({ title: `M${at}`, state, sinceMs: null }));

  it("GRU-FR-PAQZ: a list of 8 or fewer folds nothing", () => {
    expect(foldedCount(list(Array(8).fill("done")))).toBe(0);
  });

  it("GRU-FR-PAQZ: a longer list folds its leading done and skipped milestones", () => {
    expect(
      foldedCount(
        list(["done", "skipped", "done", "active", "done", "pending", "pending", "pending", "pending"]),
      ),
    ).toBe(3);
    expect(foldedCount(list(Array(9).fill("pending")))).toBe(0);
    expect(foldedCount(list(Array(9).fill("done")))).toBe(9);
  });
});
