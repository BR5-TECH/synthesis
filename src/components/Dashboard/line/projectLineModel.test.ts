/** The pure parts of the project line (`PRL-project-line.md`). */
import { describe, expect, it } from "vitest";

import { coverageResult, factoryState, gaps, hldIndex, item, plan } from "../../../test/factoryFixtures";
import type { DeliveryMilestones, FactoryItem, FactoryState } from "../../../types";
import { dueWords, featureWords, gapWords, markOf, needsWords, projectLine, type MarkKind, type ProjectLineInput, type TaskMark } from "./projectLineModel";

const milestones = (current = "m1"): DeliveryMilestones =>
  ({
    source: { kind: "file", flowId: "plan", path: "plan.flow.md" },
    planName: "Plan",
    milestones: [
      { itemId: "m1", name: "Beta", due: "2027-03-31", release: "R1", current: current === "m1" },
      { itemId: "m2", name: "GA", due: null, release: null, current: current === "m2" },
    ],
    readAt: null,
    stale: false,
  }) as unknown as DeliveryMilestones;

const input = (extra: Partial<ProjectLineInput> = {}): ProjectLineInput => ({
  milestones: milestones(),
  plan: plan(),
  state: factoryState(),
  index: hldIndex(),
  gaps: null,
  coverage: null,
  component: null,
  ...extra,
});

const names = (id: string) => ({ t1: "Tokenize" })[id] ?? id;

describe("the mark of an item", () => {
  const merge = (state: string, rule: string) => ({ merge: { state, rule, reasons: [] } }) as unknown as Partial<FactoryItem>;
  it.each<[string, Partial<FactoryItem>, MarkKind, string]>([
    ["merged", { status: "merged" }, "merged", "merged"],
    ["failed", { status: "failed" }, "failed", "decide"],
    ["a question", { status: "awaiting_author" }, "you", "answer it"],
    ["a green merge that asks", { status: "awaiting_merge", ...merge("green", "ask") }, "you", "merge it"],
    ["a merge that is not green", { status: "awaiting_merge", ...merge("not_green", "green") }, "you", "merge it"],
    ["a green merge with the green rule", { status: "awaiting_merge", ...merge("green", "green") }, "agent", "merges when green"],
    ["a run", { status: "running", latestRun: { pass: 2 } as FactoryItem["latestRun"] }, "agent", "pass 2"],
    ["a task that is not approved", { status: "not_approved" }, "you", "approve it"],
    ["no text", { status: "not_approved", taskText: null }, "none", "no text yet"],
    ["ready, with no level that starts it", { status: "ready" }, "you", "start it"],
    ["ready, with a level that starts it", { status: "ready", level: "next_gate" }, "waits", "starts soon"],
    ["ready after a discard", { status: "ready", level: "next_gate", waitsAfterDiscard: true }, "you", "start it"],
    ["ready after a discard and a Go", { status: "ready", level: "next_gate", waitsAfterDiscard: true, startAccepted: true }, "waits", "starts soon"],
    ["ready, with no free slot", { status: "ready", waitsForSlot: true }, "waits", "waits for a free slot"],
    ["held", { status: "held", heldFor: ["t1"] }, "waits", "after Tokenize"],
    ["on the shelf", { status: "shelved" }, "waits", "on the shelf"],
    ["a dependency", { status: "waiting", waitsOn: ["t1"] }, "waits", "after Tokenize"],
  ])("PRL-FR-SAQH, WQU-FR-VPYW: %s", (_name, extra, kind, next) => {
    expect(markOf(item("t9", "task", extra), names)).toEqual({ kind, next });
  });
});

describe("the words of a feature", () => {
  const mark = (kind: MarkKind, next = ""): TaskMark => ({ id: next + kind, itemId: null, name: "", kind, next });
  it.each<[string, TaskMark[], string, boolean]>([
    ["no task", [], "not planned", false],
    ["a failure wins over all", [mark("you", "answer it"), mark("failed")], "failed", true],
    ["only approvals", [mark("you", "approve it"), mark("you", "approve it"), mark("merged")], "2 to approve", true],
    ["one question", [mark("you", "answer it"), mark("agent")], "asks you", true],
    ["different decisions", [mark("you", "answer it"), mark("you", "merge it")], "2 wait for you", true],
    ["a run", [mark("agent"), mark("waits")], "runs", true],
    ["all merged", [mark("merged"), mark("merged")], "merged", false],
    ["only waits", [mark("merged"), mark("waits")], "waits", false],
    ["nothing started", [mark("none")], "not started", false],
  ])("PRL-FR-HFVU, PRL-FR-LNNO: %s", (_name, marks, words, keeps) => {
    const feature = { ...featureWords(marks) };
    expect(feature.words).toBe(words);
    expect(needsWords(feature as Parameters<typeof needsWords>[0])).toBe(keeps);
  });
});

describe("the whole line", () => {
  it("PRL-FR-FZXI, PRL-FR-SMRG: the milestones in plan order, a mark for each task in queue order, and the other work in the milestone", () => {
    const state = factoryState({ order: ["t2", "t1", "x1", "t3", "t4", "x2"] });
    const line = projectLine(input({ state }));
    expect(line.done).toEqual([]);
    expect(line.milestones.map((m) => [m.name, m.current, m.merged, m.total])).toEqual([["Beta", true, 0, 5], ["GA", false, 0, 1]]);
    // The release defect has no milestone, so it stands with the current one.
    expect(line.milestones[0].features.map((f) => [f.name, f.marks.map((m) => m.id)])).toEqual([
      ["Card capture", ["t2", "t1"]],
      ["Refunds", ["t3"]],
      ["Other work", ["x1", "x2"]],
    ]);
  });

  it("PRL-FR-FZXI: the finished milestones before the current one fold", () => {
    const line = projectLine(input({ milestones: milestones("m2") }));
    expect(line.done.map((m) => m.name)).toEqual(["Beta"]);
    expect(line.milestones.map((m) => m.name)).toEqual(["GA"]);
  });

  it("PRL-FR-NWRC: a task that is not in the plan has its own name, and a number until the name is read", () => {
    const state = factoryState({
      unpublished: ["d-8", "d-9"].map((taskId) => ({ taskId, featureId: "f2", itemId: null })) as unknown as FactoryState["unpublished"],
    });
    const refunds = projectLine(input({ state, taskNames: new Map([["d-9", "Refund emails"]]) })).milestones[0].features[1];
    expect(refunds.marks.slice(-2).map((m) => m.name)).toEqual(["Task 1, not in the plan", "Refund emails"]);
  });

  it("PRL-FR-SMRG, PRL-FR-AOUG: a task that is not in the plan has a mark, and a feature that is delivered outside has one mark", () => {
    const state = factoryState({
      unpublished: [{ taskId: "d-9", featureId: "f2", itemId: null }] as unknown as FactoryState["unpublished"],
      items: factoryState().items.map((i) => (i.itemId === "f1" ? { ...i, deliveredOutside: true } : i)),
    });
    const [capture, refunds] = projectLine(input({ state })).milestones[0].features;
    expect(capture).toMatchObject({ outside: true, words: "merged", marks: [{ id: "f1", kind: "merged" }] });
    expect(refunds.marks.map((m) => [m.id, m.next])).toEqual([["t3", "approve it"], ["d-9", "approve it"]]);
  });

  it("PRL-FR-VMGU, PRL-FR-VIAO: features with no plan stand at the end, and a changed one and old coverage are named", () => {
    const line = projectLine(
      input({
        gaps: { ...gaps(), unplanned: ["FA-3"], changedSincePlanned: [{ featureId: "FA-1", itemIds: ["f1"] }] } as unknown as ProjectLineInput["gaps"],
        coverage: [coverageResult({ old: true })],
      }),
    );
    expect(line.loose.map((f) => [f.name, f.marks.length])).toEqual([["Alerts", 0]]);
    expect(line.milestones[0].features[0]).toMatchObject({ gap: "changed", coverageOld: true });
    expect(gapWords(line.hld)).toBe("1 not planned yet, 1 changed after the plan");
    expect(gapWords({ files: [], features: 2, unplanned: 0, changed: 0 })).toBeNull();
  });

  it("PRL-FR-DSEZ: with no plan the features of the HLD follow it, and with no HLD the line is empty", () => {
    const none = { ...milestones(), milestones: [] } as DeliveryMilestones;
    const line = projectLine(input({ milestones: none, plan: null, state: null }));
    expect(line.empty).toBe(false);
    expect(line.loose.map((f) => f.name)).toEqual(["Capture", "Payouts", "Alerts", "Refund API"]);
    expect(projectLine(input({ milestones: none, plan: null, state: null, index: { files: [], duplicates: [] } })).empty).toBe(true);
  });

  it("PRL-FR-YHJH: a component keeps its features, and an item with no HLD feature stands under Program alone", () => {
    const line = projectLine(input({ component: "server" }));
    expect(line.milestones[0].features.map((f) => f.name)).toEqual(["Refunds"]);
    expect(line.hld).toMatchObject({ files: ["server/HLD.md"], features: 1 });
  });
});

it("PRL-FR-HFVU: a due date in words", () => {
  expect([dueWords("2027-03-31"), dueWords("2027-03-31", true), dueWords("soon")]).toEqual(["31 Mar", "31 Mar 2027", "soon"]);
});
