/**
 * The pure parts of the task tab (CRA), the batch decision (BTD),
 * and the run tab (FRT).
 */
import { describe, expect, it } from "vitest";

import { planOf } from "../../../state/factoryPlan";
import { factoryState, item, PLAN_DOC, PLAN_RAW } from "../../../test/factoryFixtures";
import { makeRun } from "../../../test/graduationFixtures";
import type { FactoryItem, ProjectAgenticStageIntegrations } from "../../../types";
import {
  autonomyLine,
  batchTitle,
  freeSlots,
  holdList,
  limitLine,
  pausedLine,
  primaryLabel,
  refusalWords,
  startedWords,
  startsCells,
} from "./btdModel";
import {
  approvalRefusal,
  countLine,
  taskBadge,
  taskKind,
  taskPath,
  taskOfRowId,
  linkRefusal,
  nextToApprove,
  createRefusal,
  createTasksLabel,
  createTasksTitle,
  unpublishedRowId,
} from "./featureTasksModel";
import {
  afterDiscard,
  budgetSpent,
  costGateLine,
  failureHeadline,
  railBadge,
  railRows,
  showsFailure,
  tabLabel,
  waitingRows,
} from "./frtModel";
import { layout } from "./EdgeDiagram";
import { namedOptions } from "./optionTransfer";
import {
  edgesAmong,
  overlapsAmong,
  profileOf,
  proposedAmong,
  sameReviewer,
  taskLabels,
  tasksOf,
} from "./tabModel";

const plan = () =>
  planOf(
    {
      ...PLAN_DOC,
      items: PLAN_DOC.items.map((i) => (i.id === "t1" ? { ...i, footprint: ["src/a.ts"] } : i)),
      edges: [{ id: "e1", from: "t1", to: "t2", type: "blocks" }],
    },
    PLAN_RAW,
  );

const INTEGRATIONS: ProjectAgenticStageIntegrations = {
  work: { vendor: "claude_code", resolution: "inherited", overrideVendor: null },
  review: { vendor: "codex", resolution: "overridden", overrideVendor: "codex" },
  choosable: ["claude_code", "codex"],
  backends: [],
};

describe("the shared model", () => {
  it("CRA-FR-MNRU: the tasks of a feature in queue order; a defect is its own subject", () => {
    const state = factoryState();
    expect(tasksOf(state, plan(), "f1").map((i) => i.itemId)).toEqual(["t1", "t2"]);
    expect(tasksOf(state, plan(), "x1").map((i) => i.itemId)).toEqual(["x1"]);
    expect(taskLabels(state, plan()).get("t2")).toBe("T2");
    expect(taskLabels(state, plan()).get("x1")).toBe("x1");
  });

  it("CRA-FR-VPAG, CRA-FR-WGYA, CRA-FR-MNJU: edges, proposed edges, and overlaps with no edge", () => {
    const state = factoryState({
      queueProposals: [
        {
          id: "qp1",
          change: [
            { kind: "add_edge", from: "t1", to: "t2" },
            { kind: "add_edge", from: "t2", to: "t1" },
            { kind: "set_priority", itemId: "t1", priority: "high" },
          ],
          agentId: "a",
          commentRef: "c",
          planRevision: "rev-1",
          at: "x",
        },
      ],
    });
    const edges = edgesAmong(plan(), ["t1", "t2"]);
    expect(edges).toEqual([{ from: "t1", to: "t2" }]);
    expect(proposedAmong(state, ["t1", "t2"], edges)).toEqual([{ from: "t2", to: "t1", proposalId: "qp1" }]);
    const overlaps = [
      { items: ["t1", "t2"] as [string, string], paths: ["a"] },
      { items: ["t3", "t2"] as [string, string], paths: ["b"] },
      { items: ["t3", "t2"] as [string, string], paths: ["b"] },
    ];
    expect(overlapsAmong(overlaps, ["t1", "t2", "t3"], edges, state.order)).toEqual([{ a: "t2", b: "t3", paths: ["b"] }]);
  });

  it("CRA-FR-KTEJ, CRA-FR-CSWJ: a profile names its backend or reads project default; the same reviewer is told", () => {
    const own = item("t1", "task", { profiles: { implementation: "codex", review: null } });
    expect(profileOf(own, "implementation", INTEGRATIONS)).toEqual({ ref: "codex", words: "Codex", isDefault: false });
    expect(profileOf(own, "review", INTEGRATIONS)).toEqual({ ref: "codex", words: "Codex", isDefault: true });
    expect(sameReviewer(profileOf(own, "implementation", INTEGRATIONS), profileOf(own, "review", INTEGRATIONS))).toBe(true);
    const other = item("t2", "task");
    expect(sameReviewer(profileOf(other, "implementation", INTEGRATIONS), profileOf(other, "review", INTEGRATIONS))).toBe(false);
    expect(profileOf(item("t3", "task", { profiles: { implementation: "claude_code:opus", review: null } }), "implementation", null).words).toBe(
      "Claude Code · opus",
    );
    // A protocol backend with a model shows the backend name, then the model.
    const withBackend = { ...INTEGRATIONS, backends: [{ ref: "protocol:a1", name: "Local ACP" }] } as unknown as ProjectAgenticStageIntegrations;
    const ownBackend = (profile: string) => item("t4", "task", { profiles: { implementation: profile, review: null } });
    expect(profileOf(ownBackend("protocol:a1"), "implementation", withBackend).words).toBe("Local ACP");
    expect(profileOf(ownBackend("protocol:a1:qwen3"), "implementation", withBackend).words).toBe("Local ACP · qwen3");
  });

  it("CRA-FR-VPAG: the diagram puts a blocked node in a later column and ends on a cycle", () => {
    const placed = layout(
      [
        { id: "a", label: "T1" },
        { id: "b", label: "T2" },
      ],
      [
        { from: "a", to: "b" },
        { from: "b", to: "a" },
      ],
    );
    expect(placed).toHaveLength(2);
    expect(layout([{ id: "a", label: "T1" }, { id: "b", label: "T2" }], [{ from: "a", to: "b" }])[1].x).toBeGreaterThan(0);
  });
});

describe("the task model", () => {
  it("CRA-FR-OHWR, CRA-FR-DICC: badges and the count line", () => {
    expect(taskBadge(item("a", "task"))).toBe("approved");
    expect(taskBadge(item("a", "task", { approval: "proposed" }))).toBe("to approve");
    expect(taskBadge(item("a", "task", { approval: "scope_changed" }))).toBe("scope changed");
    expect(taskBadge(item("a", "task", { taskText: null }))).toBe("no text");
    expect(countLine([item("a", "task"), item("b", "task", { approval: "proposed" })])).toBe("2 tasks in the plan · 1 approved");
  });

  it("CRA-FR-DICC, CRA-FR-RCBB: the count line names the tasks that are not in the plan where any, and their rows have ids of their own", () => {
    const items = [item("a", "task"), item("b", "task", { approval: "proposed" })];
    expect(countLine(items, 2)).toBe("2 tasks in the plan · 1 approved · 2 not in the plan");
    expect(unpublishedRowId("d-1")).toBe("task:d-1");
    expect(taskOfRowId("task:d-1")).toBe("d-1");
    expect(taskOfRowId("t1")).toBeNull();
    expect(taskOfRowId(null)).toBeNull();
  });

  it("CRA-FR-IVNM, CRA-FR-DKZS: each refusal of the creation in words, and the words of the backend for another", () => {
    expect(createRefusal({ code: "order_cycle" })).toBe("These tasks wait for each other.");
    expect(createRefusal({ code: "nothing_to_create" })).toBe("All tasks of this feature are in the plan.");
    expect(createRefusal({ code: "delivered_outside" })).toBe("GitHub reports this feature as done.");
    expect(createRefusal({ code: "stale_plan" })).toMatch(/^The plan changed since you read it/);
    expect(createRefusal({ code: "x", message: "Why." })).toBe("Why.");
  });

  it("CRA-FR-RFPI: the button names one task, several, and an action that did not end", () => {
    expect(createTasksLabel(1, false)).toBe("Add task to the plan…");
    expect(createTasksLabel(3, false)).toBe("Add 3 tasks to the plan…");
    expect(createTasksLabel(2, true)).toBe("Finish adding to the plan…");
  });

  it("CRA-FR-UZPE: the name of the dialog counts the tasks and names the feature", () => {
    expect(createTasksTitle(1, "Card capture")).toBe("Add 1 task of Card capture to the plan");
    expect(createTasksTitle(3, "Card capture")).toBe("Add 3 tasks of Card capture to the plan");
  });

  it("CRA-FR-FNIK: the next row that waits, from the top again", () => {
    const rows: FactoryItem[] = [
      item("a", "task", { approval: "proposed" }),
      item("b", "task"),
      item("c", "task", { approval: "proposed" }),
    ];
    expect(nextToApprove(rows, "a")).toBe("c");
    expect(nextToApprove(rows, "c")).toBe("a");
    expect(nextToApprove([item("a", "task")], "a")).toBeNull();
  });

  it("CRA-FR-FNIK, FOR-FR-RBYU: a row that GitHub reports as done is not the next to approve", () => {
    const rows: FactoryItem[] = [
      item("a", "task", { approval: "proposed" }),
      item("b", "task", { approval: "proposed", deliveredOutside: true }),
      item("c", "task", { approval: "proposed" }),
    ];
    expect(nextToApprove(rows, "a")).toBe("c");
    expect(nextToApprove([item("b", "task", { approval: "proposed", deliveredOutside: true })], null)).toBeNull();
  });

  it("CRA-FR-BMKK, CRA-FR-BMYQ, CRA-FR-XXEZ: place, kind, and refusal words", () => {
    expect(taskPath({ kind: "task", taskId: "d1" })).toBe(".synthesis/drafts/d1");
    expect(taskPath({ kind: "openspec", change: "add-x" })).toBe("openspec/changes/add-x");
    expect(taskKind({ kind: "openspec", change: "add-x" })).toBe("OpenSpec change");
    expect(approvalRefusal({ code: "stale_plan" })).toContain("The plan changed since you read it");
    expect(approvalRefusal("no_text")).toBe("This task has no text yet");
    expect(approvalRefusal({ code: "not_approvable" })).toBe("This item cannot be approved");
  });

  it("CRA-FR-GIPY: each refusal of a link in words", () => {
    expect(linkRefusal({ code: "unknown_task", message: "x" })).toBe("This task is not in the project. Choose another task.");
    expect(linkRefusal({ code: "unknown_change", message: "x" })).toBe("No OpenSpec change of this name is in openspec/changes/.");
    expect(linkRefusal("not_approvable")).toBe("This item cannot take a task text.");
    expect(linkRefusal(new Error("boom"))).toBe("The link was refused.");
  });
});

describe("the batch decision model", () => {
  it("BTD-FR-UKLN, BTD-FR-UXFX: the title and the autonomy line", () => {
    expect(batchTitle(4, "x")).toBe("Start 4 approved tasks?");
    expect(batchTitle(1, "Card form")).toBe("Start Card form?");
    expect(autonomyLine("step", 3)).toContain("Batch for this decision only. The project stays at Step by step.");
    expect(autonomyLine("batch", 3)).toBe("Autonomy: Batch.");
    expect(autonomyLine("step", 1)).toBe("Autonomy: Step by step.");
  });

  it("BTD-FR-TGXF, BTD-FR-MICJ, BTD-FR-YIZK: holds, Starts cells, and the primary action", () => {
    const overlaps = [{ a: "t1", b: "t2", paths: ["p"] }, { a: "t1", b: "t3", paths: ["q"] }];
    const hold = holdList(overlaps, new Map([["t1>t3", "run" as const]]));
    expect(hold).toEqual([{ itemId: "t2", until: ["t1"] }]);
    const rows = [item("t1", "task"), item("t2", "task"), item("t3", "task"), item("t4", "task", { status: "waiting", waitsOn: ["t1"] })];
    const cells = startsCells(rows, new Set(["t2"]), 1, (id) => id.toUpperCase());
    expect([...cells.values()]).toEqual(["now", "held", "when a slot is free", "after T1 merges"]);
    expect(freeSlots({ limit: 3, inUse: 1, waitingForSlot: [] })).toBe(2);
    expect(freeSlots({ limit: "unlimited", inUse: 1, waitingForSlot: [] })).toBeNull();
    expect(primaryLabel(4, 1)).toBe("Start 3 now, hold 1");
    expect(primaryLabel(3, 0)).toBe("Start 3 now");
    expect(primaryLabel(1, 0)).toBe("Start");
  });

  it("BTD-FR-IPIW, BTD-FR-SCMZ, BTD-FR-XZFB: paused, limit, and refusal words", () => {
    expect(pausedLine({ reason: "author", at: "x" })).toBe("New runs are paused by you.");
    expect(
      limitLine({ scope: { kind: "project" }, tokens: { input: 1, output: 1 }, money: 1, currency: "USD", runs: 1, runsWithoutMoney: 0, limit: { money: 120, tokens: null }, reached: true }, "Beta"),
    ).toBe("Beta reached its limit of $120.00. New runs do not start.");
    expect(refusalWords("paused")).toBe("New runs are paused.");
    expect(refusalWords("not_approved")).toContain("not approved");
    expect(refusalWords("odd")).toContain("odd");
  });
});

describe("the run tab model", () => {
  const passes = [
    { pass: 1, status: "failed" as const, task: "t", verdict: "revise" as const, findings: [{ severity: "major" as never, description: "Order not stable", affectedFiles: [], correction: "" }], startedAt: "x" },
    { pass: 2, status: "working" as const, task: "t", findings: [], startedAt: "x" },
  ];

  it("FRT-FR-RXBH: the rail badge of each state", () => {
    expect(railBadge(makeRun("r", "awaiting_author"), null)).toBe("asks you");
    expect(railBadge(makeRun("r", "reviewing"), null)).toBe("reviewing");
    expect(railBadge(makeRun("r", "proving"), null)).toBe("proving");
    expect(railBadge(makeRun("r", "failed"), null)).toBe("failed");
    expect(railBadge(makeRun("r", "working"), item("t", "task", { status: "awaiting_merge" }))).toBe("pull request");
    expect(railBadge(makeRun("r", "working"), null)).toBe("working");
  });

  it("FRT-FR-VPNQ, FRT-FR-TTJR: the rail rows of a milestone and the Waiting group with reasons", () => {
    const state = factoryState({
      items: [
        item("t1", "task", { runs: ["r1"], status: "running" }),
        item("t2", "task", { status: "held", heldFor: ["t1"] }),
        item("t3", "task", { status: "waiting", waitsOn: ["t1"] }),
        item("x1", "defect", { status: "ready" }),
      ],
      order: ["t1", "t2", "t3", "x1"],
      paused: { reason: "cost_gate", at: "x" },
    });
    const runs = new Map([["r1", makeRun("r1", "working")]]);
    expect(railRows(state, plan(), "m1", runs, null).map((r) => r.run.id)).toEqual(["r1"]);
    expect(waitingRows(state, plan(), "m1", (id) => id.toUpperCase(), "Ada").map((w) => w.reason)).toEqual([
      "starts after T1 merges",
      "waits for T1",
      "paused by the limit",
    ]);
  });

  it("FRT-FR-TTJR: the group names a hold by the default agent and a wait for a slot", () => {
    const state = factoryState({
      items: [
        item("t1", "task", { status: "held", heldFor: ["t3"], heldBy: "maintainer" }),
        item("t2", "task", { status: "ready", waitsForSlot: true }),
        item("t3", "task", { status: "ready" }),
      ],
      order: ["t1", "t2", "t3"],
    });
    expect(waitingRows(state, plan(), "m1", (id) => id.toUpperCase(), "Ada").map((w) => [w.badge, w.reason])).toEqual([
      ["held by Ada", "starts after T3 merges"],
      ["ready", "waits for a slot"],
    ]);
  });

  it.each([
    [1, 0, "1 run started"],
    [2, 1, "2 runs started, 1 starts when a slot is free"],
    [0, 2, "2 start when a slot is free"],
  ])("BTD-FR-VGSF: %i started and %i queued read %s", (started, queued, words) => {
    const ids = (n: number) => Array.from({ length: n }, (_, i) => `t${i}`);
    expect(startedWords({ started: ids(started), queued: ids(queued), held: [], refused: [] })).toBe(words);
  });

  it("FRT-FR-AHWO: the rail lists the run of an ad-hoc item in the rail of each milestone", () => {
    const state = factoryState({
      items: [item("AH-1", "adhoc", { runs: ["r1"], status: "running", name: "Fix" }), item("t1", "task", { runs: ["r2"], status: "running" })],
      order: ["AH-1", "t1"],
    });
    const runs = new Map([
      ["r1", makeRun("r1", "working")],
      ["r2", makeRun("r2", "working")],
    ]);
    expect(railRows(state, plan(), "m2", runs, null).map((r) => r.run.id)).toEqual(["r1"]);
    expect(railRows(state, plan(), "m1", runs, null).map((r) => r.run.id)).toEqual(["r1", "r2"]);
  });

  it("FRT-FR-VESF, FRT-FR-BJFY, FRT-FR-PZXM: failure, label, and headline", () => {
    const spent = makeRun("r", "awaiting_author");
    expect(budgetSpent(spent)).toBe(true);
    expect(showsFailure(spent)).toBe(true);
    expect(showsFailure(makeRun("r", "awaiting_author", { escalation: { origin: "work", raisedAt: "x", reason: "r", questions: [] } as never }))).toBe(false);
    expect(tabLabel("FA-7 T2", makeRun("r", "failed"))).toBe("Run FA-7 T2 · failed");
    expect(tabLabel("FA-7 T2", makeRun("r", "working"))).toBe("Run FA-7 T2");
    const headline = failureHeadline(spent, ["FA-7 T3", "D-4"]);
    expect(headline).toContain("did not end inside the pass budget");
    expect(headline).toContain("Nothing is merged. 2 tasks wait: FA-7 T3, D-4. Other runs continue.");
  });

  it("FRT-FR-AYNV, DCC-FR-QYYU: after a discard a task waits for the author, and a correction for its merge", () => {
    expect(afterDiscard(makeRun("r", "working"))).toBe("The task then waits until you start it again.");
    expect(afterDiscard(makeRun("r", "working", { sentBackFromRunId: "r1" }))).toBe("The task then waits for its merge again.");
  });

  it("FRT-FR-HQHM: the cost gate names the scope, the spend, the limit, and the runs in flight", () => {
    const line = costGateLine(
      { scope: { kind: "milestone", itemId: "m2" }, tokens: { input: 4_000_000, output: 900_000 }, money: 108, currency: "USD", runs: 9, runsWithoutMoney: 0, limit: { money: 120, tokens: null }, reached: true },
      "M2",
      2,
    );
    expect(line).toBe("Cost gate: M2 has spent $108.00 of its $120.00 limit. 4.9M tokens so far. New runs are paused. 2 runs in flight continue.");
  });

  it("FRT-FR-BJLJ: an agent message names the options of the open question", () => {
    expect(namedOptions("Option 2 fits. Not option 9, and option 2 again; also option 1.", 3)).toEqual([2, 1]);
    expect(namedOptions("No choice here.", 3)).toEqual([]);
  });
});
