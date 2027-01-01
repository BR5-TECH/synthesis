/** The pure parts of the implementation queue (`IMQ-implementation-queue.md`). */
import { describe, expect, it } from "vitest";

import { factoryState, hldIndex, item, plan } from "../../../test/factoryFixtures";
import type { FactoryItem, FactoryState } from "../../../types";
import type { FactoryBrief } from "../../../types/factoryBrief";
import { mergedRows, workQueue, type WorkQueueInput } from "./queueModel";

const run = (pass: number, phase: "work" | "review" | "proof") => ({ pass, phase }) as FactoryItem["latestRun"];

const input = (items: FactoryItem[], extra: Partial<FactoryState> = {}, component: string | null = null): WorkQueueInput => ({
  state: factoryState({ items, order: items.map((i) => i.itemId).reverse(), ...extra }),
  plan: plan(),
  milestones: null,
  index: hldIndex(),
  component,
});

const rows = (list: { name: string; next: string }[]) => list.map((r) => [r.name, r.next]);

describe("the queue", () => {
  const items = [
    item("t1", "task", { status: "running", latestRun: run(2, "review") }),
    item("t2", "task", { status: "awaiting_merge", merge: { state: "green", rule: "green", reasons: [] } as never }),
    item("t3", "task", { status: "waiting", waitsOn: ["t1"] }),
    item("t4", "task", { status: "ready" }),
    item("x1", "defect", { status: "held" }),
    item("x2", "defect", { status: "shelved" }),
    item("f1", "feature", { status: "running" }),
  ];

  it("IMQ-FR-IKVE, IMQ-FR-LRHZ, IMQ-FR-AVOC: running and next hold tasks in queue order, each with what is next", () => {
    const queue = workQueue(input(items));
    expect(rows(queue.running)).toEqual([["Card form", "merges when green"], ["Tokenize", "pass 2 · review"]]);
    expect(rows(queue.next)).toEqual([["Decline text", "held"], ["Payout schedule", "start it"], ["Refund API", "after Tokenize"]]);
    expect(queue.waits).toEqual([]);
  });

  it("IMQ-FR-ULZM: a row names its feature and its milestone", () => {
    expect(workQueue(input(items)).running[1].place).toBe("Card capture · Beta");
  });

  it("IMQ-FR-LRHZ, IMQ-FR-KWXD: work that is not approved is never in next, and it is counted for the author", () => {
    const queue = workQueue(
      input(
        [
          item("t1", "task", { status: "not_approved" }),
          item("t2", "task", { status: "not_approved", taskText: null }),
          item("t3", "task", { status: "awaiting_merge" }),
          item("t4", "task", { status: "awaiting_author" }),
          item("x1", "defect", { status: "failed" }),
          item("x2", "defect", { status: "awaiting_author" }),
        ],
        { unpublished: [{ taskId: "d-9", featureId: "f1", itemId: null }] as unknown as FactoryState["unpublished"] },
      ),
    );
    expect(queue.next).toEqual([]);
    expect(queue.running).toEqual([]);
    expect(queue.waits).toEqual(["2 to approve", "1 to merge", "1 failed", "2 ask you"]);
  });

  it.each(["work", "review", "proof"] as const)("IMQ-FR-IKVE: the words of the phase %s", (phase) => {
    const word = { work: "builds", review: "review", proof: "proof" }[phase];
    const queue = workQueue(input([item("t1", "task", { status: "running", latestRun: run(1, phase) })]));
    expect(queue.running[0].next).toBe(`pass 1 · ${word}`);
  });

  it("IMQ-FR-CZAF: a task that is not in the plan counts one time, and only for its component", () => {
    const unpublished = [
      { taskId: "d-1", featureId: "f1", itemId: null },
      { taskId: "d-2", featureId: "f2", itemId: null },
      { taskId: "d-3", featureId: "f2", itemId: "t3" },
    ] as unknown as FactoryState["unpublished"];
    const items = [
      item("f1", "feature", { hld: ["FA-1"] }),
      item("f2", "feature", { hld: ["SV-1"] }),
      item("t3", "task", { hld: ["SV-1"], status: "not_approved" }),
    ];
    expect(workQueue(input(items, { unpublished }, "server")).waits).toEqual(["2 to approve"]);
  });

  it("IMQ-FR-CZAF, HLI-FR-RIGY: a component filters the rows by the linked parts, also where the HLD alone names the task", () => {
    const items = [
      item("t1", "task", { hld: ["FA-1"] }),
      item("t3", "task", { hld: ["SV-1"] }),
      item("t4", "task", { hld: [], linked: ["SV-1"] }),
    ];
    const queue = workQueue(input(items, {}, "server"));
    expect(queue.next.map((r) => r.itemId).sort()).toEqual(["t3", "t4"]);
  });

  it("IMQ-FR-XEJP: merged today holds each item that the brief reports as merged one time", () => {
    const changed = [
      { itemId: "t1", after: "merged" },
      { itemId: "t1", after: "merged" },
      { itemId: "t2", after: "running" },
      { itemId: "f1", after: "merged" },
    ];
    const merged = mergedRows(input(items), { changed } as unknown as FactoryBrief);
    expect(merged.map((r) => r.itemId)).toEqual(["t1"]);
    expect(mergedRows(input(items), null)).toEqual([]);
  });
});
