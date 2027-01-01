/**
 * Shared test data of the Factory region: a plan, a Factory state, an HLD
 * index, gaps, an inbox, and spend answers. Tests only.
 */
import { planOf, type FactoryPlan } from "../state/factoryPlan";
import type { FlowDocument } from "../state/flowDocument";
import type {
  FactoryItem,
  FactorySettings,
  FactoryState,
  HldGaps,
  HldIndex,
  InboxItem,
  Spend,
  TaskCoverage,
} from "../types";

/** Milestone m1 (release R1) holds features f1, f2 and the defect x1; m2 holds f3. */
export const PLAN_DOC: FlowDocument = {
  version: 3,
  name: "Plan",
  references: [],
  items: [
    { id: "m1", kind: "milestone", name: "Beta" },
    { id: "f1", kind: "feature", name: "Card capture", parentId: "m1" },
    { id: "t1", kind: "task", name: "Tokenize", parentId: "f1" },
    { id: "t2", kind: "task", name: "Card form", parentId: "f1" },
    { id: "f2", kind: "feature", name: "Refunds", parentId: "m1" },
    { id: "t3", kind: "task", name: "Refund API", parentId: "f2" },
    { id: "x1", kind: "defect", name: "Decline text", parentId: "m1" },
    { id: "m2", kind: "milestone", name: "GA" },
    { id: "f3", kind: "feature", name: "Payouts", parentId: "m2" },
    { id: "t4", kind: "task", name: "Payout schedule", parentId: "f3" },
    { id: "x2", kind: "defect", name: "Release defect" },
  ],
  edges: [],
};

/** The raw JSON fields that the parser of this build may not keep. */
export const PLAN_RAW = {
  items: [
    { id: "m1", release: "R1" },
    { id: "x2", release: "R1" },
    { id: "t2", priority: "high" },
  ],
};

export const plan = (): FactoryPlan => planOf(PLAN_DOC, PLAN_RAW);

export function item(itemId: string, kind: FactoryItem["kind"], extra: Partial<FactoryItem> = {}): FactoryItem {
  return {
    itemId,
    kind,
    approval: "approved",
    approvedAt: null,
    taskText: { kind: "task", taskId: `d-${itemId}` },
    taskBranch: null,
    runs: [],
    status: "ready",
    waitsOn: [],
    externalWaits: [],
    blockedOnTracker: false,
    heldFor: [],
    hld: [],
    linked: extra.hld ?? [],
    offHld: false,
    deliveredOutside: false,
    level: "step",
    profiles: { implementation: null, review: null },
    latestRun: null,
    ...extra,
  };
}

export function factoryState(extra: Partial<FactoryState> = {}): FactoryState {
  return {
    planRevision: "rev-1",
    autonomy: { project: "step", items: [] },
    mergeRule: { project: "ask", features: [] },
    shelf: [],
    gos: [],
    paused: null,
    items: [
      item("f1", "feature", { hld: ["FA-1"], taskText: null, status: "waiting" }),
      item("t1", "task", { hld: ["FA-1"], status: "awaiting_merge", runs: ["r-t1"] }),
      item("t2", "task", { hld: ["FA-1"], status: "waiting", waitsOn: ["t1"] }),
      item("f2", "feature", { hld: ["SV-1"], approval: "proposed", taskText: null, status: "not_approved" }),
      item("t3", "task", { hld: ["SV-1"], approval: "proposed", status: "not_approved" }),
      item("x1", "defect", { offHld: true, status: "failed", runs: ["r-x1"] }),
      item("f3", "feature", { hld: ["FA-2"], taskText: null, status: "waiting" }),
      item("t4", "task", { hld: ["FA-2"], status: "awaiting_author", runs: ["r-t4"] }),
      item("x2", "defect", { offHld: true, status: "running", runs: ["r-x2"] }),
    ],
    order: ["t1", "x1", "t2", "t3", "t4", "x2"],
    queueProposals: [],
    unpublished: [],
    roles: { planning: null, floor: null, reconcile: null, architecture: null },
    ...extra,
  };
}

export const hldIndex = (): HldIndex => ({
  files: [
    {
      path: "docs/HLD.md",
      component: "desktop",
      missing: false,
      parts: [
        { key: "FA-1", kind: "requirement", requirementId: "FA-1", title: "Capture", section: null, line: 3, level: null, textHash: "h1", tickets: [] },
        { key: "FA-2", kind: "requirement", requirementId: "FA-2", title: "Payouts", section: null, line: 9, level: null, textHash: "h2", tickets: [] },
        { key: "FA-3", kind: "requirement", requirementId: "FA-3", title: "Alerts", section: null, line: 12, level: null, textHash: "h3", tickets: [] },
      ],
    },
    {
      path: "server/HLD.md",
      component: "server",
      missing: false,
      parts: [{ key: "SV-1", kind: "requirement", requirementId: "SV-1", title: "Refund API", section: null, line: 2, level: null, textHash: "h4", tickets: [] }],
    },
  ],
  duplicates: [],
  legacyIds: false,
});

/** The coverage result of `f1`: one covered requirement and three gaps. */
export function coverageResult(extra: Partial<TaskCoverage> = {}): TaskCoverage {
  const none = { sources: [], evidence: "", missing: "" };
  return {
    featureId: "f1",
    status: "gaps",
    old: false,
    at: "2026-12-20T09:00:00Z",
    agent: "planner",
    requirements: [
      { id: "S1.1", kind: "scenario", title: "a refund below the limit", state: "covered", sources: ["d-t1"], evidence: "completes at once", missing: "" },
      { id: "S1.2", kind: "scenario", title: "a refund above the limit waits", state: "not_covered", ...none },
      { id: "AC1", kind: "criterion", title: "the decision is recorded", state: "partial", sources: ["d-t1"], evidence: "records the agent", missing: "no time" },
    ],
    other: [{ text: "Works offline", state: "not_covered", ...none }],
    unused: ["d-2"],
    tasks: [
      { id: "d-t1", kind: "task", itemId: "t1", name: "Refund API" },
      { id: "d-2", kind: "task", itemId: null, name: "Rename the panel" },
    ],
    notJudged: [{ itemId: "t9", name: "Tidy up" }],
    ...extra,
  };
}

export const gaps = (): HldGaps => ({
  unplanned: ["FA-3"],
  changedSincePlanned: [{ featureId: "SV-1", itemIds: ["f2"] }],
  offHld: ["x1", "x2"],
  unknownCitations: [],
  linked: [],
  decisions: [],
  missingDecisions: [],
  findings: [],
  checkedAt: null,
  changedSections: [],
});

export function inboxItem(id: string, kind: InboxItem["kind"], extra: Partial<InboxItem> = {}): InboxItem {
  const group: InboxItem["group"] =
    kind === "run_question" || kind === "failed_run" || kind === "cost_gate"
      ? "blocks_work"
      : kind === "merge"
        ? "merges"
        : "approvals";
  return {
    id,
    kind,
    group,
    title: `Title ${id}`,
    itemId: null,
    itemIds: [],
    featureIds: [],
    runId: null,
    proposalRef: null,
    askedBy: null,
    waitingCount: 0,
    since: "2026-11-14T11:56:00.000Z",
    // DIB-FR-VRDP: null unless the agent of a run question waits.
    liveUntil: null,
    ...extra,
  };
}

export function spend(extra: Partial<Spend> = {}): Spend {
  return {
    scope: { kind: "project" },
    tokens: { input: 1_000_000, output: 200_000 },
    money: 41.2,
    currency: "USD",
    runs: 5,
    runsWithoutMoney: 1,
    limit: null,
    reached: false,
    ...extra,
  };
}

export const settings = (extra: Partial<FactorySettings> = {}): FactorySettings => ({
  hldPaths: ["docs/HLD.md"],
  components: [],
  roles: { planning: null, floor: null, reconcile: null, architecture: null },
  proofOfDelivery: true,
  autonomy: "step",
  mergeRule: "ask",
  itemAutonomy: [],
  ...extra,
});
