/*
 * Factory stand-in (FOR, DIB, SPL, HLI), for UI auditing only.
 *
 * The Factory works on the seeded delivery plan of `mock-flow-plan.ts`
 * ("Payments v2"). Its HLD is `flows/payments-hld.md`, with six features
 * PAY-1 to PAY-6. The state holds one item in each interesting status, so the
 * HLD line, the decision inbox, and the work queue of the Dashboard show each
 * marker.
 *
 * Flags: `?factoryNone` answers with no HLD file, `?hldMany` with several, `?factoryComponents` names
 * two components, `?factoryLimitReached` marks the spend of Beta as reached,
 * `?factoryStalePlan` refuses each apply with `stale_plan`, `?factoryFails`
 * refuses `get_factory_state`, `?factoryInboxMany` adds rows so a group
 * shows `N more`, and `?factoryHldUnset` serves the HLD paths as unset (null).
 * `?factoryLinkRefuse=<code>` refuses each `link_task_text` with that
 * code (`unknown_task`, `unknown_change`, `not_approvable`), and
 * `?factoryStoriesFlow` serves the stories of a feature from a Flow
 * description (RMP-FR-WOTA). `set_factory_limit` keeps the limits it is given
 * (FRG-FR-DEIV) and refuses as SPL-FR-OPOU says. `add_feature_tasks`
 * creates the tasks under the feature with `?deliveryGithub`, and in the state
 * alone without it. `?factoryCreatePartial` stops its first call after the
 * first task. The feature f5 has no task, for the planning entry.
 * `?factoryManyTasks` adds 14 open tasks with long names to f1
 * (`mock-flow-plan.ts`), `?changeSetProposal` adds the task d-5 to it
 * (`mock-change-set.ts`), and `?factoryNextGate` sets the level `next_gate`.
 */

import { goChangeInbox, ticketInbox } from "./mock-plan-proposal";
import { conflictInbox } from "./mock-conflicts";
import { driftInbox } from "./mock-drift";
import { intakeInbox } from "./mock-intake";
import { briefInvoke } from "./mock-factory-brief";
import { acceptedRows, goInvoke, goRows, mergeOf, recommendedRows } from "./mock-factory-go";
import { deliveryIsGithub } from "./mock-delivery";
import { MANY_TASKS } from "./mock-flow-plan";
import { LARGE_PLAN } from "./mock-large-plan";
import { MORE_HLD_FILES } from "./mock-factory-surfaces";
import { NOT_HANDLED } from "./mock-github-polling";
import { createGithubTask } from "./mock-github-plan";
import { T7_LIVE_UNTIL, T7_RESTS, runNoteInboxRows } from "./mock-factory-runs";

/** The names of the tasks of `mock-core.ts` that are tasks that are not in the plan. */
const TASK_NAMES: Record<string, string> = { "d-1": "NAW-new-artifact", "d-2": "Comments export" };

/** `?factoryCreatePartial`: whether the first call of `add_feature_tasks` still stops. */
let createStops = new URLSearchParams(location.search).has("factoryCreatePartial");

const flag = (name: string) => new URLSearchParams(location.search).has(name);

function fire(name: string, payload: unknown = {}) {
  queueMicrotask(() => {
    const emit = (globalThis as Record<string, unknown>).__fireBusEvent as
      | ((n: string, p?: unknown) => void)
      | undefined;
    emit?.(name, payload);
  });
}

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString();

type Item = Record<string, any>;

const item = (
  itemId: string,
  kind: "feature" | "task" | "defect",
  status: string,
  extra: Partial<Item> = {},
): Item => ({
  itemId,
  kind,
  approval: status === "not_approved" ? "proposed" : "approved",
  approvedAt: status === "not_approved" ? null : minutesAgo(600),
  taskText: null,
  taskBranch: null,
  runs: [],
  status,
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
});

// FOR-FR-YIZH: the latest run of a task or a defect.
const run = (runId: string, state: string, pass: number, phase: "work" | "review" | "proof", proof: string | null = null) => ({
  runId,
  state,
  pass,
  phase,
  proof,
});

const task = (taskId: string) => ({ kind: "task", taskId });

let revision = 1;
let state: Item = {
  planRevision: `rev-${revision}`,
  autonomy: { project: "step", items: [{ itemId: "m2", level: "batch" }] },
  mergeRule: { project: "ask", features: [] },
  shelf: [],
  gos: [],
  paused: null,
  items: [
    item("f1", "feature", "waiting", { hld: ["PAY-1"] }),
    item("t1", "task", "awaiting_merge", {
      hld: ["PAY-1"],
      taskText: task("d-tok"),
      runs: ["run-t1"],
      taskBranch: "factory/t1",
      latestRun: run("run-t1", "completed", 2, "proof", "attached"),
    }),
    item("t2", "task", "waiting", { hld: ["PAY-1"], taskText: task("d-card"), waitsOn: ["t1"] }),
    item("t3", "task", "not_approved", {
      hld: ["PAY-1"],
      taskText: { kind: "openspec", change: "add-3ds-challenge" },
    }),
    item("f2", "feature", "not_approved", { hld: ["PAY-2"] }),
    item("t4", "task", "not_approved", { hld: ["PAY-2"] }),
    item("t5", "task", "not_approved", { hld: ["PAY-2"] }),
    item("t6", "task", "not_approved", { hld: ["PAY-2"] }),
    item("x1", "defect", "failed", {
      taskText: task("d-decline"),
      runs: ["run-x1"],
      offHld: true,
      latestRun: run("run-x1", "failed", 1, "work"),
    }),
    item("f3", "feature", "waiting", { hld: ["PAY-3"] }),
    // DIB-FR-VRDP: `run-t7` asks while its turn runs, unless
    // `?factoryRestingQuestion` rests it in `awaiting_author`.
    item("t7", "task", T7_RESTS ? "awaiting_author" : "running", {
      hld: ["PAY-3"],
      taskText: task("d-velocity"),
      runs: ["run-t7"],
      latestRun: run("run-t7", T7_RESTS ? "awaiting_author" : "working", 2, "work"),
    }),
    item("f4", "feature", "waiting", { hld: ["PAY-4"], level: "batch" }),
    // `?maintainer`: t8 is held by the Maintainer. `?factorySlots`: it waits for a slot.
    item("t8", "task", flag("maintainer") ? "held" : "ready", {
      hld: ["PAY-4"],
      taskText: task("d-payout"),
      level: "batch",
      heldFor: flag("maintainer") ? ["t7"] : [],
      heldBy: flag("maintainer") ? "maintainer" : null,
      waitsForSlot: flag("factorySlots"),
    }),
    item("f5", "feature", "not_approved", { hld: ["PAY-5"], approval: "scope_changed" }),
    ...MANY_TASKS.map((t) => item(t.id, "task", "not_approved", { hld: ["PAY-1"] })),
  ],
  order: ["t1", "x1", "t7", "t2", "t3", "t4", "t5", "t6", "t8", ...MANY_TASKS.map((t) => t.id)],
  // CRA-FR-WGYA: a proposed edge between two tasks of Card capture.
  queueProposals: [
    { id: "qp-1", change: [{ kind: "add_edge", from: "t2", to: "t3" }], agentId: "planner", commentRef: "c-1", planRevision: "rev-1", at: minutesAgo(20) },
  ],
  // FOR-FR-OBVS: two tasks of Card capture that are not in the plan yet, in an order.
  unpublished: [
    { featureId: "f1", taskId: "d-2", after: [], itemId: null },
    { featureId: "f1", taskId: "d-1", after: ["d-2"], itemId: null },
    ...(flag("changeSetProposal") ? [{ featureId: "f1", taskId: "d-5", after: [], itemId: null }] : []),
  ],
  roles: { planning: null, floor: null, reconcile: null, architecture: null },
};

// `?largeplan`: the items of the large plan, after the seeded ones in the order.
for (const i of LARGE_PLAN.factoryItems) {
  state.items.push(
    item(i.itemId, i.kind, i.status, {
      hld: i.hld,
      latestRun: i.status === "running" ? run(`run-${i.itemId}`, "working", 1, "review") : null,
    }),
  );
  if (i.kind === "task") state.order.push(i.itemId);
}

let settings: Item = {
  // HLI-FR-MNWL: `factoryHldUnset` serves the unset paths as null.
  hldPaths: flag("factoryHldUnset") ? null : flag("factoryNone") ? [] : ["flows/payments-hld.md"],
  components: flag("factoryComponents")
    ? [
        { name: "checkout", path: "flows" },
        { name: "payouts", path: "payouts" },
      ]
    : [],
  roles: { planning: null, floor: null, reconcile: null, architecture: null },
  proofOfDelivery: true,
  maintainerActs: false,
  autonomy: "step",
  mergeRule: "ask",
  itemAutonomy: [{ itemId: "m2", level: "batch" }],
};

const FEATURES = [
  ["PAY-1", "Card capture", "Checkout"],
  ["PAY-2", "Refunds", "Checkout"],
  ["PAY-3", "Fraud rules", "Risk"],
  ["PAY-4", "Payouts", "Settlement"],
  ["PAY-5", "Disputes", "Settlement"],
  ["PAY-6", "Chargeback alerts", "Settlement"],
];

const HLD_FILE = "flows/payments-hld.md";

const hldPart = (key: string, kind: string, title: string, section: string | null, line: number, level: number | null = null) => ({
  key,
  kind,
  requirementId: kind === "requirement" ? key : null,
  title,
  section,
  line,
  level,
  textHash: `hash-${key}`,
  tickets: [],
});

function hldIndex() {
  if (flag("factoryNone")) return { files: [], duplicates: [], legacyIds: false };
  // HPN-FR-WXMB: the headings of the body, as `mock-factory-surfaces.ts` has them.
  const parts: Item[] = [hldPart("Payments v2 HLD", "section", "Payments v2 HLD", null, 1, 1), hldPart("Capabilities", "section", "Capabilities", null, 5, 2)];
  let section = "";
  [...FEATURES, ...LARGE_PLAN.hldFeatures].forEach(([id, title, capability], i) => {
    if (capability && capability !== section) {
      section = capability;
      parts.push(hldPart(section, "section", section, "Capabilities", 8 + i * 6, 3));
    }
    parts.push(hldPart(id, "requirement", title, section || null, 10 + i * 6));
  });
  // HPN-FR-QMTB: a business feature with no ID, which the last check reports.
  parts.push(hldPart("Export", "feature", "Export", null, 60));
  return {
    files: [
      { path: HLD_FILE, component: flag("factoryComponents") ? "checkout" : null, missing: false, parts },
      // HPN-FR-UTAO: `?hldMany` has three more documents: one with a title, one
      // with no title, and one that is missing.
      ...(flag("hldMany")
        ? [
            ...MORE_HLD_FILES.map((file) => ({
              path: file.path,
              component: null,
              missing: false,
              parts: file.headings.map(([level, title], i) => hldPart(title, "section", title, null, 1 + i * 4, level)),
            })),
            { path: "flows/retired-hld.md", component: null, missing: true, parts: [] },
          ]
        : []),
    ],
    duplicates: [],
    legacyIds: !converted,
  };
}

let converted = false;
const decisions: { part: string; decision: string }[] = [];

// HPN-FR-QMTB, RMP-FR-WVPE: `?hldUnchecked` answers no gap and no check.
const gaps = () => (flag("hldUnchecked") ? uncheckedGaps() : checkedGaps());

const uncheckedGaps = () => ({
  ...checkedGaps(),
  unplanned: [],
  changedSincePlanned: [],
  unknownCitations: [],
  findings: [],
  checkedAt: null,
  changedSections: [],
});

const checkedGaps = () => ({
  unplanned: ["PAY-6", ...LARGE_PLAN.unplanned].filter((p) => !decisions.some((d) => d.part === p && d.decision === "no_ticket")),
  changedSincePlanned: [{ featureId: "PAY-5", itemIds: ["f5"] }],
  offHld: ["x1"],
  unknownCitations: [{ featureId: "PAY-12", itemIds: ["t4"] }],
  linked: ["PAY-1", "PAY-2", "PAY-3", "PAY-4", "PAY-5"].map((p, i) => ({ featureId: p, itemIds: [`f${i + 1}`] })),
  decisions,
  missingDecisions: [],
  findings: [
    { kind: "partial", part: "PAY-2", ticket: "f2", text: "The tickets give no partial refund." },
    { kind: "no_ticket", part: "Export", ticket: null, text: "No ticket delivers the export." },
  ].filter((f) => !decisions.some((d) => d.part === f.part)),
  checkedAt: "2026-12-30T10:00:00Z",
  changedSections: ["Settlement"],
});

/** HLI-FR-LWSD: one decision of the author, or its removal. */
function decidePart(part: string, decision: string | null): null {
  const at = decisions.findIndex((d) => d.part === part);
  if (at >= 0) decisions.splice(at, 1);
  if (decision) decisions.push({ part, decision });
  fire("hld-index-changed", {});
  return null;
}

/** HLC: the preview of a conversion, with the kinds that the author chose. */
function conversion(choices: { id: string; kind: string }[]) {
  const kindOf = (id: string) => choices.find((c) => c.id === id)?.kind ?? (id === "PAY-6" ? "requirement" : "feature");
  const ids = FEATURES.map(([id, title]) => ({ id, title, path: HLD_FILE, kind: kindOf(id), name: kindOf(id) === "feature" ? title : id }));
  return {
    basis: `basis-${choices.map((c) => `${c.id}:${c.kind}`).join(",")}`,
    ids,
    tickets: [
      { itemId: "issue-12", name: "Card capture at checkout", before: ["PAY-1"], after: ["Card capture"] },
      { itemId: "issue-15", name: "Refunds of card payments", before: ["PAY-2, PAY-6"], after: ["Refunds", "PAY-6"] },
    ],
    specifications: ["specifications/core/PAY-capture.md", "specifications/ui/RFD-refunds.md"],
    hldFiles: [HLD_FILE],
    noTicket: [{ id: "PAY-5", name: "Disputes", specifications: ["specifications/core/DSP-disputes.md"] }],
    unconverted: [{ id: "PAY-4", reason: "name_taken" }],
  };
}

function applyConversion(): Item {
  converted = true;
  fire("hld-index-changed", {});
  return { tickets: 2, specifications: 2, hldFiles: 1, failures: [], unconverted: [{ id: "PAY-4", reason: "name_taken" }] };
}

function inbox() {
  const rows: Item[] = [
    {
      id: "q:run-t7",
      kind: "run_question",
      group: "blocks_work",
      title: "Which velocity window applies to a new card?",
      itemId: "t7",
      itemIds: ["t7"],
      featureIds: ["PAY-3"],
      runId: "run-t7",
      proposalRef: null,
      askedBy: "implementation agent",
      waitingCount: 0,
      since: minutesAgo(4),
      // INB-FR-FBQS: the agent waits while its call is live.
      liveUntil: T7_LIVE_UNTIL,
    },
    {
      id: "f:run-x1",
      kind: "failed_run",
      group: "blocks_work",
      title: "Decline message: review did not end in 3 passes",
      itemId: "x1",
      itemIds: ["x1"],
      featureIds: [],
      runId: "run-x1",
      proposalRef: null,
      askedBy: null,
      waitingCount: 0,
      since: minutesAgo(18),
    },
  ];
  if (state.paused?.reason === "cost_gate") {
    rows.push({
      id: "c:gate",
      kind: "cost_gate",
      group: "blocks_work",
      title: "The cost limit of Beta is reached",
      itemId: null,
      itemIds: [],
      featureIds: [],
      runId: null,
      proposalRef: null,
      askedBy: null,
      waitingCount: 0,
      since: minutesAgo(2),
    });
  }
  rows.push(...goRows(state), ...recommendedRows());
  if (flag("factoryInboxMany")) {
    for (let i = 0; i < 4; i += 1) {
      rows.push({
        id: `h:${i}`,
        kind: "hld_hunk",
        group: "approvals",
        title: "payments-hld.md",
        itemId: null,
        itemIds: [],
        featureIds: ["PAY-6"],
        runId: null,
        proposalRef: { kind: "prompt", id: `p-${i}` },
        askedBy: "@architect",
        waitingCount: 0,
        since: minutesAgo(200 + i),
      });
    }
  }
  // DIB-FR-PGHP / DIB-FR-WQQN: a proposed follow-up of run-t7, after the queue proposals.
  rows.push(...runNoteInboxRows());
  rows.push(
    {
      id: "m:t1",
      kind: "merge",
      group: "merges",
      title: "Tokenize card numbers",
      itemId: "t1",
      itemIds: ["t1"],
      featureIds: ["PAY-1"],
      runId: "run-t1",
      proposalRef: null,
      askedBy: null,
      waitingCount: 1,
      since: minutesAgo(30),
      reviewVerdict: "ready",
      reviewCount: 2,
      proofAttached: true,
      pullRequestState: "open",
      merge: mergeOf(state),
    },
  );
  return rows.filter((row) => !acceptedRows.has(row.id));
}

// SPL-FR-ZZMH: the limits of the milestones and the releases, by scope key.
const limits = new Map<string, { money: number | null; tokens: number | null }>([["m:m1", { money: 120, tokens: null }]]);
const limitKey = (scope: Item) => (scope?.kind === "release" ? `r:${scope.name}` : `m:${scope?.itemId}`);

/** SPL-FR-HYLY: reached where the money or the tokens are at or above a limit. */
function withLimit(scope: Item, answer: Item) {
  const limit = scope?.kind === "project" ? null : (limits.get(limitKey(scope)) ?? null);
  const tokens = answer.tokens.input + answer.tokens.output;
  const over =
    !!limit &&
    ((limit.money !== null && answer.money !== null && answer.money >= limit.money) ||
      (limit.tokens !== null && tokens >= limit.tokens));
  return { ...answer, limit, reached: over || (limitKey(scope) === "m:m1" && flag("factoryLimitReached")) };
}

function spend(scope: Item) {
  const base = { scope, currency: "USD" as string | null, runs: 6, runsWithoutMoney: 1 };
  if (scope?.kind === "milestone" && scope.itemId === "m1") {
    return withLimit(scope, { ...base, tokens: { input: 2_400_000, output: 310_000 }, money: 41.2 });
  }
  if (scope?.kind === "milestone") {
    return withLimit(scope, { ...base, tokens: { input: 52_000, output: 9_000 }, money: null, currency: null, runs: 1, runsWithoutMoney: 1 });
  }
  return withLimit(scope, { ...base, tokens: { input: 3_100_000, output: 420_000 }, money: 63.4 });
}

/** SPL-FR-OPOU: store or remove the limit of a milestone or a release. */
function setLimit(scope: Item, limit: Item | null) {
  if (!scope || scope.kind === "project") {
    return Promise.reject({ code: "limit_scope_unsupported", message: "The project has no limit." });
  }
  if (limit) {
    const values = [limit.money, limit.tokens].filter((v) => v !== null && v !== undefined);
    if (values.length === 0 || values.some((v) => typeof v !== "number" || !(v > 0))) {
      return Promise.reject({ code: "limit_invalid", message: "The limit is not valid." });
    }
    limits.set(limitKey(scope), { money: limit.money ?? null, tokens: limit.tokens ?? null });
  } else {
    limits.delete(limitKey(scope));
  }
  fire("factory-spend-changed", { scopes: [scope] });
  return spend(scope);
}

function changed() {
  revision += 1;
  state = { ...state, planRevision: `rev-${revision}` };
  fire("factory-changed", { revision: state.planRevision });
  fire("factory-inbox-changed", { count: inbox().length });
}

/** FOR-FR-DBTP: the order after a change. A raised priority moves the item first. */
function orderAfter(change: Item[]): string[] {
  let order = [...state.order];
  for (const step of change) {
    if (step.kind === "set_priority") {
      order = order.filter((id) => id !== step.itemId);
      if (step.priority === "high") order.unshift(step.itemId);
      else order.push(step.itemId);
    }
    if (step.kind === "add_edge") {
      order = order.filter((id) => id !== step.to);
      const at = order.indexOf(step.from);
      order.splice(at + 1, 0, step.to);
    }
  }
  return order;
}

const setItem = (itemId: string, patch: Item) => {
  state = { ...state, items: state.items.map((i: Item) => (i.itemId === itemId ? { ...i, ...patch } : i)) };
  return state.items.find((i: Item) => i.itemId === itemId);
};

/**
 * RMP-FR-AZRJ: a feature that an accepted roadmap row added to the plan
 * (`mock-factory-surfaces.ts`). It waits for its approval.
 */
export function addFactoryFeature(itemId: string, hld: string[]): void {
  if (state.items.some((i: Item) => i.itemId === itemId)) return;
  state = { ...state, items: [...state.items, item(itemId, "feature", "not_approved", { hld })] };
  changed();
}

if (flag("factoryNextGate")) {
  state.autonomy.project = "next_gate";
  for (const i of state.items) if (i.level === "step") i.level = "next_gate";
}

/** MPR-FR-GVOD / FOR-FR-KZHC: set the order of a task that is not in the plan, add it, or drop it (`after` null). */
export function reworkUnpublished(featureId: string, taskId: string, after: string[] | null): void {
  const kept = state.unpublished.filter((u: Item) => u.taskId !== taskId);
  const held = state.unpublished.find((u: Item) => u.taskId === taskId);
  if (after === null) state.unpublished = kept;
  else if (held) held.after = after;
  else state.unpublished = [...kept, { featureId, taskId, after, itemId: null }];
  changed();
}

/** The Factory commands; NOT_HANDLED for every other one. */
export function factoryInvoke(cmd: string, a: Record<string, any>): unknown {
  const brief = briefInvoke(cmd, a, inbox);
  if (brief !== undefined) return brief;
  const given = goInvoke(cmd, a, { state: () => state, set: (next) => (state = next), setItem, changed });
  if (given !== undefined) return given;
  switch (cmd) {
    case "get_factory_state":
      if (flag("factoryFails")) return Promise.reject({ code: "no_project_open", message: "No project is open." });
      return structuredClone({ ...state, items: state.items.map((i: Item) => (i.status === "awaiting_merge" ? { ...i, merge: mergeOf(state) } : i)) });
    case "set_factory_autonomy": {
      const { scope, level } = a;
      if (scope?.kind === "item") {
        const rest = state.autonomy.items.filter((m: Item) => m.itemId !== scope.itemId);
        state = {
          ...state,
          autonomy: { ...state.autonomy, items: level ? [...rest, { itemId: scope.itemId, level }] : rest },
        };
      } else {
        state = { ...state, autonomy: { ...state.autonomy, project: level } };
        settings = { ...settings, autonomy: level };
      }
      changed();
      return structuredClone(state);
    }
    case "pause_factory":
      if (!state.paused) state = { ...state, paused: { reason: a.reason, at: new Date().toISOString() } };
      changed();
      return structuredClone(state);
    case "resume_factory":
      state = { ...state, paused: null };
      changed();
      return structuredClone(state);
    case "approve_factory_item": {
      if (a.planRevision !== state.planRevision) return Promise.reject({ code: "stale_plan", message: "The plan changed." });
      const done = setItem(a.itemId, { approval: "approved", approvedAt: new Date().toISOString(), status: "ready" });
      changed();
      return done;
    }
    // FOR-FR-MNAD: Ready approves, and with `?readyStarts` it also starts a run.
    case "get_ready_effect":
      return { status: "Ready", approves: true, startsRun: new URLSearchParams(location.search).has("readyStarts") };
    case "revoke_factory_approval": {
      const done = setItem(a.itemId, { approval: "proposed", approvedAt: null, status: "not_approved" });
      changed();
      return done;
    }
    case "link_task_text": {
      // FOR-FR-SDXP / FOR-FR-HUXS: a container refuses; `?factoryLinkRefuse=<code>` refuses with that code.
      const refuse = new URLSearchParams(location.search).get("factoryLinkRefuse");
      if (refuse) return Promise.reject({ code: refuse, message: refuse });
      const target = state.items.find((i: Item) => i.itemId === a.itemId);
      if (!target || (target.kind !== "task" && target.kind !== "defect")) {
        return Promise.reject({ code: "not_approvable", message: "The item cannot be approved." });
      }
      const done = setItem(a.itemId, { taskText: a.taskText });
      changed();
      return done;
    }
    case "add_feature_tasks": {
      // FOR-FR-NVRM to FOR-FR-FDHE: a task for each task of the feature, approved last.
      const set = state.unpublished.filter((u: Item) => u.featureId === a.featureId);
      if (set.length === 0) return Promise.reject({ code: "nothing_to_create", message: "Nothing to create." });
      if (a.planRevision !== state.planRevision) return Promise.reject({ code: "stale_plan", message: "The plan changed." });
      const after = (id: string): string[] => a.order.find((o: Item) => o.taskId === id)?.after ?? [];
      if (set.some((u: Item) => after(u.taskId).some((id) => after(id).includes(u.taskId)))) {
        return Promise.reject({ code: "order_cycle", message: "The tasks wait for each other." });
      }
      const feature = state.items.find((i: Item) => i.itemId === a.featureId);
      const stop = createStops;
      createStops = false;
      for (const u of set) {
        if (u.itemId) continue;
        const name = TASK_NAMES[u.taskId] ?? u.taskId;
        u.itemId = deliveryIsGithub() ? createGithubTask(name, a.featureId, "", u.taskId) : `new-${u.taskId}`;
        state.items.push(item(u.itemId, "task", "not_approved", { approval: "proposed", hld: feature?.hld ?? [], taskText: task(u.taskId) }));
        state.order.push(u.itemId);
        if (stop) break;
      }
      const tasks = set.map((u: Item) => ({ taskId: u.taskId, itemId: u.itemId }));
      if (stop) {
        changed();
        const error = { code: "github_unreachable", message: "GitHub did not answer.", taskId: null };
        return { tasks, complete: false, error, statusError: null };
      }
      if (a.approve) {
        for (const id of [a.featureId, ...tasks.map((t: Item) => t.itemId)]) setItem(id, { approval: "approved" });
      }
      state.unpublished = state.unpublished.filter((u: Item) => u.featureId !== a.featureId);
      changed();
      return { tasks, complete: true, error: null, statusError: null };
    }
    case "set_factory_item_profile": {
      // FOR-FR-TFKN: a profile change keeps the approval and adds no marker.
      const current = state.items.find((i: Item) => i.itemId === a.itemId);
      const done = setItem(a.itemId, { profiles: { ...current?.profiles, [a.role]: a.profile } });
      changed();
      return done;
    }
    // TCV-FR-YUSN: `coverageOld` marks the result old, `coverageNone` serves none.
    case "load_task_coverage":
      return flag("coverageNone")
        ? []
        : [
            {
              featureId: "f1",
              status: "gaps",
              old: flag("coverageOld"),
              at: minutesAgo(125),
              agent: "planner",
              requirements: [
                { id: "S1.1", kind: "scenario", title: "a card is tokenized", state: "covered", sources: ["d-2"], evidence: "The server receives a token and never the number", missing: "" },
                { id: "S1.2", kind: "scenario", title: "a card that the network declines shows the reason in the words of the shopper", state: "not_covered", sources: [], evidence: "", missing: "" },
                { id: "Q1", kind: "quality", title: "No card number is in a log", state: "partial", sources: ["d-1"], evidence: "The form logs no number", missing: "the logs of the payment service" },
              ],
              other: [{ text: "The checkout works with a screen reader", state: "not_covered", sources: [], evidence: "", missing: "" }],
              unused: ["d-1"],
              tasks: [
                { id: "d-2", kind: "task", itemId: null, name: "Tokenize the card" },
                { id: "d-1", kind: "task", itemId: null, name: "Rename the checkout panel" },
              ],
              notJudged: [{ itemId: "t2", name: "Card form" }],
            },
          ];
    case "load_feature_stories":
      return {
        text: [
          "Full card capture for the hosted checkout, with tokenization before any server sees the number.",
          "",
          "Value: no card data in our logs",
          "",
          "### S1 Tokenize",
          "",
          "```gherkin",
          "Scenario: a card is tokenized",
          "  Given the hosted checkout",
          "  When the shopper enters a card",
          "  Then the server receives a token",
          "```",
        ].join("\n"),
        source: "file",
        // FOR-FR-EXVF: a Flow description is a `file` source with no path.
        path: flag("factoryStoriesFlow") ? null : "flows/payments-hld.md",
      };
    case "release_factory_hold": {
      const held = state.items.find((i: Item) => i.itemId === a.itemId);
      if (!held || held.status !== "held") return Promise.reject({ code: "not_held", message: "The item has no hold to release." });
      Object.assign(held, { status: "ready", heldFor: [], heldBy: null });
      fire("factory-changed", { revision: state.planRevision });
      return structuredClone(state);
    }
    case "start_factory_runs": {
      // FOR-FR-OEMA: a ready item starts, a held one waits, and each other is refused with its status.
      const held = new Set((a.hold ?? []).map((h: Item) => h.itemId));
      const result = { started: [] as string[], held: [] as string[], refused: [] as Item[] };
      for (const id of a.itemIds ?? []) {
        const it = state.items.find((i: Item) => i.itemId === id);
        if (state.paused) result.refused.push({ itemId: id, reason: "paused" });
        else if (!it || it.status !== "ready") result.refused.push({ itemId: id, reason: it?.status ?? "unknown_item" });
        else if (held.has(id)) {
          setItem(id, { status: "held" });
          result.held.push(id);
        } else {
          setItem(id, { status: "running" });
          result.started.push(id);
        }
      }
      changed();
      return result;
    }
    case "restart_factory_item": {
      // FOR-FR-EMCT: the task runs again on its task branch.
      if (state.paused) return Promise.reject({ code: "paused", message: "New runs are paused." });
      setItem(a.itemId, { status: "running" });
      changed();
      return { runId: "run-restarted" };
    }
    case "get_run_pull_request":
      // RPR-FR-INSP: the task that waits for its merge has an open pull request.
      // A test sets `__runPullRequests[runId]` to give another run an answer.
      if (a.runId !== "run-t1") {
        return (window as unknown as { __runPullRequests?: Record<string, unknown> })
          .__runPullRequests?.[String(a.runId)];
      }
      return {
        targetBranch: "main",
        prNote: null,
        pullRequest: {
          number: 42,
          url: "https://github.com/acme/widgets/pull/42",
          state: "open",
          head: "factory/t1",
          base: "main",
          createdAt: minutesAgo(30),
          stateCheckedAt: minutesAgo(1),
        },
      };
    case "send_back_factory_item": {
      // FOR-FR-KDSM: a new run corrects the work on the task branch.
      const it = state.items.find((i: Item) => i.itemId === a.itemId);
      if (state.paused) return Promise.reject({ code: "paused", message: "New runs are paused." });
      if (it?.status !== "awaiting_merge") return Promise.reject({ code: it?.status ?? "unknown_item", message: "The task does not wait for its merge." });
      setItem(a.itemId, { status: "running" });
      changed();
      return { runId: "run-sent-back" };
    }
    case "merge_factory_task":
      return { result: "nothing_to_merge", writes: [{ repository: "", branch: "main", files: 0, state: "merged", reason: null }] };
    case "preview_queue_change":
      return {
        order: orderAfter(a.change ?? []),
        // FOR-FR-TNQM: every overlap of the plan after the change.
        overlaps: [
          { items: ["t2", "t7"], paths: ["specifications/ui/LIB-library.md"] },
          { items: ["t2", "t3"], paths: ["specifications/ui/LIB-library.md"] },
        ],
        addedOverlaps: (a.change ?? []).length === 0 ? [] : [
          { items: ["t2", "t7"], paths: ["specifications/ui/LIB-library.md"] },
          // CRA-FR-MNJU: two tasks of Card capture with no edge between them.
          { items: ["t2", "t3"], paths: ["specifications/ui/LIB-library.md"] },
        ],
        removedOverlaps: [],
        approvalsReset: [],
      };
    case "apply_queue_change":
      if (flag("factoryStalePlan") || a.planRevision !== state.planRevision) {
        return Promise.reject({ code: "stale_plan", message: "The plan changed." });
      }
      state = { ...state, order: orderAfter(a.change ?? []) };
      changed();
      return structuredClone(state);
    case "decide_queue_proposal":
      return structuredClone(state);
    case "get_factory_settings":
      return structuredClone(settings);
    case "set_factory_settings": {
      const next = a.settings as Item;
      const names = (next.components ?? []).map((c: Item) => c.name);
      if (names.some((n: string) => !n) || new Set(names).size !== names.length) {
        return Promise.reject({ code: "factory_settings_invalid", message: "A component name is empty or repeats.", key: "components" });
      }
      if ((next.components ?? []).some((c: Item) => !c.path || c.path.startsWith("/") || c.path.includes(".."))) {
        return Promise.reject({ code: "factory_settings_invalid", message: "A component path must be project-relative.", key: "components" });
      }
      settings = structuredClone(next);
      fire("hld-index-changed", {});
      return structuredClone(settings);
    }
    case "list_factory_inbox": {
      // FIN: the rows of a request from outside stand before the goes.
      const rows = inbox();
      const at = rows.findIndex((r) => r.group !== "blocks_work");
      rows.splice(at < 0 ? rows.length : at, 0, ...intakeInbox(), ...goChangeInbox(), ...ticketInbox());
      // DIB-FR-QWEN: before the merges.
      const merges = rows.findIndex((r) => r.group === "merges");
      rows.splice(merges < 0 ? rows.length : merges, 0, ...conflictInbox(), ...driftInbox());
      return rows;
    }
    case "load_factory_spend":
      return spend(a.scope);
    case "set_factory_limit":
      return setLimit(a.scope, a.limit ?? null);
    case "load_hld_index":
      return hldIndex();
    case "load_hld_gaps":
      return gaps();
    case "decide_hld_part":
      return decidePart(a.part, a.decision ?? null);
    case "preview_hld_conversion":
      return conversion(a.choices ?? []);
    case "apply_hld_conversion":
      return applyConversion();
    case "load_hld_trace": {
      const feature = FEATURES.find(([id]) => id === a.featureId);
      if (!feature) return Promise.reject({ code: "unknown_feature", message: "The feature is in no HLD file." });
      return {
        feature: { id: feature[0], title: feature[1], path: "flows/payments-hld.md", line: 10, textHash: `hash-${feature[0]}` },
        items: state.items.filter((i: Item) => i.hld.includes(feature[0])).map((i: Item) => ({ itemId: i.itemId, kind: i.kind, name: i.itemId, status: i.status })),
        tasks: [],
        runs: [],
        commits: [],
      };
    }
    default:
      return NOT_HANDLED;
  }
}
