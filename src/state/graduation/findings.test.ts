/**
 * Where each finding and each conflict of a run stands
 * (`../../../specifications/ui/RTL-run-timeline.md`).
 */
import { describe, expect, it } from "vitest";

import { makeMergeData, makeObservability, makeRun } from "../../test/graduationFixtures";
import { entry, finding, item, milestone, revised, steps } from "../../test/timelineFixtures";
import {
  conflictStateLabel,
  countFindingStates,
  findingState,
  findingStateLabel,
  runConflicts,
  runFindings,
  severityCounts,
} from "./findings";
import type { FindingRecord } from "../../types/graduation";
import type { TurnSteps } from "./snapshot";

const run = (findings: FindingRecord[]) => makeRun("r1", "working", { checkpoint: { findings } });

const stateOf = (record: FindingRecord, held: TurnSteps | null, live = true) =>
  findingState(runFindings(run([record]))[0], { steps: held, live });

const only = (...items: ReturnType<typeof item>[]) => steps([milestone("M", "in_progress", ...items)]);

describe("the state of a finding", () => {
  it("RTL-FR-PVJR: a resolved and an advisory finding keep the state of the record", () => {
    const active = only(item("Fix", "in_progress", "R1.1"));
    expect(stateOf(entry("R1.1", "resolved"), active)).toBe("verified");
    expect(stateOf(entry("R1.1", "advisory"), active)).toBe("advisory");
  });

  it.each([
    ["an active item", [item("Fix", "in_progress", "R1.1")], true, "fixing"],
    ["an active item and a done one", [item("A", "done", "R1.1"), item("B", "in_progress", "R1.1")], true, "fixing"],
    ["an active item of a turn that ended", [item("Fix", "in_progress", "R1.1")], false, "in_plan"],
    ["done items alone", [item("A", "done", "R1.1"), item("B", "done", "R1.1")], true, "fixed"],
    ["a done item and a waiting one", [item("A", "done", "R1.1"), item("B", "pending", "R1.1")], true, "in_plan"],
    ["a done item and a skipped one", [item("A", "done", "R1.1"), item("B", "skipped", "R1.1")], true, "fixed"],
    ["a skipped item alone", [item("A", "skipped", "R1.1")], true, "open"],
    ["an item for another finding", [item("A", "done", "R1.10")], true, "open"],
  ] as const)("RTL-FR-PVJR, RTL-FR-FZZP: an open finding with %s", (_label, items, live, state) => {
    expect(stateOf(entry("R1.1"), only(...items), live)).toBe(state);
  });

  it("RTL-FR-FZZP: with no steps that speak, an open finding is open", () => {
    expect(stateOf(entry("R1.1"), null)).toBe("open");
  });

  it("RTL-FR-KNAT: the counts stand in one order and leave out the empty ones", () => {
    const counts = countFindingStates(["open", "in_plan", "verified", "open", null]);
    expect(counts.map(({ state, count }) => `${count} ${findingStateLabel(state)}`)).toEqual([
      "1 verified",
      "1 in plan",
      "2 open",
    ]);
  });

  it("RTL-FR-CSZH: the severities are counted from the most severe, without zeros", () => {
    const of = (...severities: Array<"critical" | "major" | "minor">) =>
      severityCounts(severities.map((severity) => finding("R1.1", { severity })));
    expect(of("minor", "critical", "minor")).toBe("1 critical, 2 minor");
    expect(of()).toBe("");
  });
});

describe("a run with no findings ledger", () => {
  const bare = (id: string) => finding(id, { id: null });

  it("RTL-FR-GHQZ: a finding with no ID is named by its pass and its place, and has no state", () => {
    const old = makeRun("r1", "working", {
      observability: makeObservability({
        passes: [revised(1, [], { findings: Array.from({ length: 10 }, (_, at) => bare(`${at}`)) })],
      }),
    });
    const held = runFindings(old);
    expect(held.map((one) => one.id).slice(-2)).toEqual(["R1.9", "R1.10"]);
    expect(findingState(held[9], { steps: null, live: true })).toBeNull();
    // The ID is for the eye alone: the record stays as it was.
    expect(old.observability?.passes?.[0].findings[9].id).toBeNull();
  });

  it("RTL-FR-GHQZ: a pass that has two records gives the findings of the later one", () => {
    const held = runFindings(
      makeRun("r1", "working", {
        observability: makeObservability({
          passes: [
            revised(1, [], { findings: [bare("a"), bare("b")] }),
            revised(1, [], { findings: [bare("c")] }),
          ],
        }),
      }),
    );
    expect(held.map((one) => [one.id, one.finding.description])).toEqual([["R1.1", "Finding c"]]);
  });

  it("RTL-FR-JGVW, RTL-FR-ATYO: a record of an unknown version gives no finding", () => {
    expect(
      runFindings(
        makeRun("r1", "working", {
          observability: makeObservability({
            observabilityVersion: 2 as 1,
            passes: [revised(1, ["R1.1"])],
          }),
        }),
      ),
    ).toEqual([]);
  });
});

describe("the state of a conflict", () => {
  const merge = makeRun("m1", "working", {
    merge: makeMergeData({
      conflicts: Array.from({ length: 10 }, (_, at) => ({
        path: `src/${at + 1}.ts`,
        baseChange: "updated",
        streamChange: "updated",
      })),
    }),
  });
  const held = only(
    item("A", "in_progress", "C1"),
    item("B", "done", "C2"),
    item("C", "pending", "C10"),
  );
  const states = (pass: number | null, reviewed = false) =>
    runConflicts(merge, pass, { steps: held, live: true }, reviewed)
      .filter((one) => ["C1", "C2", "C3", "C10"].includes(one.id))
      .map((one) => (one.state ? conflictStateLabel(one.state) : null));

  it("RTL-FR-XUCR: the steps of the work turn give the state, and pass 1 names what they leave out", () => {
    expect(states(1)).toEqual(["settling", "settled", "unresolved", "in plan"]);
  });

  it("RTL-FR-XUCR: a later pass gives no state to a path that no item names", () => {
    expect(states(2)).toEqual(["settling", "settled", null, "in plan"]);
    expect(states(null)[2]).toBeNull();
  });

  it("RTL-FR-XUCR: after a ready review each conflict is reviewed", () => {
    expect(states(1, true)).toEqual(["reviewed", "reviewed", "reviewed", "reviewed"]);
  });

  it("RTL-FR-BOGV: a run that is no merge run has no conflict", () => {
    expect(runConflicts(makeRun("r1"), 1, { steps: held, live: true }, false)).toEqual([]);
  });
});
