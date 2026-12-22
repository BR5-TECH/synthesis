/**
 * The steps of one turn, from its snapshots
 * (`../../../specifications/ui/RTL-run-timeline.md`).
 */
import { describe, expect, it } from "vitest";

import { SINCE, item, milestone, snapshotOf, steps } from "../../test/timelineFixtures";
import {
  activePlace,
  countItems,
  countSteps,
  foldedCount,
  itemsSettled,
  nowOfSnapshot,
  placeAddressing,
  revisionMarks,
  stepsFromSnapshot,
  stepState,
  stepStateLabel,
} from "./snapshot";

const raw = (over: Record<string, unknown> = {}) =>
  JSON.stringify({
    event: "milestones",
    schema: 2,
    revision: 1,
    milestones: [{ title: "Read", status: "done", since: SINCE }],
    now: null,
    ...over,
  });

describe("the steps that a snapshot gives", () => {
  it("RTL-FR-COWN: a snapshot of the newest schema reads whole", () => {
    const held = steps(
      [milestone("Settle", "in_progress", item("Lock", "done", "R1.1", "C2"), item("Test", "pending"))],
      { revision: 3, planChange: "The lock is slow.", now: "Writing the queue" },
    );
    expect(stepsFromSnapshot(snapshotOf(held))).toEqual(held);
    expect(nowOfSnapshot(snapshotOf(held))).toBe("Writing the queue");
  });

  it("RTL-FR-COWN: a snapshot of schema 1 has revision 0 and no items", () => {
    const read = stepsFromSnapshot(raw({ schema: undefined, revision: undefined }));
    expect(read?.revision).toBe(0);
    expect(read?.planChange).toBeNull();
    expect(read?.milestones).toEqual([milestone("Read", "done")]);
  });

  it.each([
    ["no JSON", "Reading the code"],
    ["a list", "[]"],
    ["another event", raw({ event: "message" })],
    ["a newer schema", raw({ schema: 3 })],
    ["no milestone", raw({ milestones: [] })],
    ["an unknown status", raw({ milestones: [{ title: "Read", status: "paused" }] })],
    ["a blank title", raw({ milestones: [{ title: " ", status: "done" }] })],
    [
      "an address that is no text",
      raw({
        milestones: [
          { title: "A", status: "done", items: [{ title: "B", status: "done", addresses: [1] }] },
        ],
      }),
    ],
    ["items that are no list", raw({ milestones: [{ title: "A", status: "done", items: "B" }] })],
  ])("RTL-FR-COWN: %s is no snapshot, and never an error", (_label, summary) => {
    expect(stepsFromSnapshot(summary)).toBeNull();
    expect(nowOfSnapshot(summary)).toBeNull();
  });

  it("RTL-FR-QHCK: a time that does not parse is no time", () => {
    const read = stepsFromSnapshot(
      raw({ milestones: [{ title: "Read", status: "in_progress", since: "soon" }] }),
    );
    expect(read?.milestones[0].sinceMs).toBeNull();
  });
});

describe("what one step shows", () => {
  it("RTL-FR-MQEN: a turn that works, and one that ended, name the states in words", () => {
    const words = (live: boolean) =>
      (["pending", "in_progress", "done", "skipped"] as const).map((status) =>
        stepStateLabel(stepState(status, live)),
      );
    expect(words(true)).toEqual(["waiting", "active", "done", "skipped"]);
    expect(words(false)).toEqual(["not started", "not finished", "done", "skipped"]);
  });

  it("RTL-FR-AVJR: a count holds each item, and each milestone with no item, and no skipped one", () => {
    const held = steps([
      milestone("Read", "done"),
      milestone("Settle", "in_progress", item("A", "done"), item("B", "in_progress"), item("C", "skipped")),
      milestone("Old", "skipped"),
      milestone("Check", "pending"),
    ]);
    expect(countSteps(held)).toEqual({ done: 2, active: 1, waiting: 1, total: 4 });
    expect(countItems(held.milestones[1])).toEqual({ done: 1, active: 1, waiting: 0, total: 2 });
    expect(countSteps(steps([milestone("Old", "skipped")])).total).toBe(0);
  });

  it("RTL-FR-GJOL: a milestone is settled where each item is done or skipped", () => {
    expect(itemsSettled(milestone("A", "done", item("1", "done"), item("2", "skipped")))).toBe(true);
    expect(itemsSettled(milestone("A", "done", item("1", "done"), item("2", "pending")))).toBe(false);
    expect(itemsSettled(milestone("A", "done"))).toBe(false);
  });

  it("RTL-FR-UHIU: more than 8 milestones fold the settled ones at the start", () => {
    const list = (settled: number, total: number) =>
      Array.from({ length: total }, (_, at) =>
        milestone(`M${at}`, at >= settled ? "pending" : at % 2 ? "skipped" : "done"),
      );
    expect(foldedCount(list(5, 8))).toBe(0);
    expect(foldedCount(list(5, 9))).toBe(5);
    expect(foldedCount(list(0, 9))).toBe(0);
    expect(foldedCount(list(9, 9))).toBe(9);
  });

  it("RTL-FR-BEPU: the first active item comes before an active milestone", () => {
    expect(
      activePlace(
        steps([
          milestone("A", "in_progress", item("1", "done")),
          milestone("B", "in_progress", item("2", "done"), item("3", "in_progress")),
        ]),
      ),
    ).toEqual({ milestone: 1, item: 1 });
    expect(activePlace(steps([milestone("A", "done"), milestone("B", "in_progress")]))).toEqual({
      milestone: 1,
      item: null,
    });
    expect(activePlace(steps([milestone("A", "done")]))).toBeNull();
  });

  it("RTL-FR-LILR: the first item that addresses an ID, by the whole ID", () => {
    const held = steps([
      milestone("A", "done", item("1", "done", "R1.10")),
      milestone("B", "done", item("2", "done"), item("3", "done", "R2.1", "R1.1")),
      milestone("C", "done", item("4", "done", "R1.1")),
    ]);
    expect(placeAddressing(held, "R1.1")).toEqual({ milestone: 1, item: 1 });
    expect(placeAddressing(held, "R9.9")).toBeNull();
  });
});

describe("the marks of a revised plan", () => {
  it("RTL-FR-EUKG: a new title has a mark, and a title that is gone is named once", () => {
    const marks = revisionMarks(
      steps([milestone("Settle", "in_progress", item("Queue", "pending"), item("Test", "pending"))]),
      steps([
        milestone("Settle", "in_progress", item("Lock", "pending"), item("Test", "pending")),
        milestone("Document", "pending", item("Lock", "pending")),
      ]),
    );
    expect(["Settle", "Queue", "Test"].map(marks.isNew)).toEqual([false, true, false]);
    expect(marks.dropped).toEqual([
      { title: "Lock", milestone: "Settle" },
      { title: "Document", milestone: null },
    ]);
  });

  it("RTL-FR-EUKG: an item that moved to another milestone is neither new nor dropped", () => {
    const marks = revisionMarks(
      steps([milestone("B", "pending", item("Lock", "pending"))]),
      steps([milestone("A", "pending", item("Lock", "pending"))]),
    );
    expect(marks.isNew("Lock")).toBe(false);
    expect(marks.dropped).toEqual([{ title: "A", milestone: null }]);
  });
});
