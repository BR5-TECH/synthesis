/*
 * `?largeplan`: a large delivery plan on top of the seeded one, so the folded
 * project line (PRL-FR-LNNO), all features (AFT), and the work queue (IMQ) can
 * be seen. It adds three finished milestones before Beta, more features in Beta,
 * GA, and v2.1, two later milestones, and HLD features with no plan. Every list
 * is empty without the parameter.
 */

const large = typeof location !== "undefined" && new URLSearchParams(location.search).has("largeplan");

type Status = "merged" | "running" | "ready" | "waiting" | "held" | "not_approved" | "failed" | "awaiting_author" | "no_text";

const planItems: Record<string, unknown>[] = [];
const factoryItems: { itemId: string; kind: "feature" | "task"; status: Status; hld: string[] }[] = [];
const hldFeatures: string[][] = [];
const unplanned: string[] = [];

const NAMES = [
  "Saved cards", "Invoice export", "Ledger export", "Settlement report", "Webhook retries", "Merchant onboarding",
  "Tax lines", "Currency conversion", "Subscription billing", "Payment links", "Audit trail", "Rate limits",
  "Partner payouts", "Receipt emails", "Address checks", "Bank debits",
  "Reconciliation of the daily settlement files with the ledger of the merchant",
];

let next = 0;
const feature = (milestone: string, tasks: Status[]) => {
  next += 1;
  const id = `lf${next}`;
  const hld = `PAY-${100 + next}`;
  const name = next <= NAMES.length ? NAMES[next - 1] : `${NAMES[next % 16]} ${next}`;
  planItems.push({ id, kind: "feature", name, parentId: milestone });
  factoryItems.push({ itemId: id, kind: "feature", status: tasks.every((s) => s === "merged") ? "merged" : "waiting", hld: [hld] });
  hldFeatures.push([hld, name, "Scale"]);
  tasks.forEach((status, at) => {
    const task = `${id}t${at + 1}`;
    planItems.push({ id: task, kind: "task", name: `${name}: part ${at + 1}`, parentId: id });
    factoryItems.push({ itemId: task, kind: "task", status, hld: [hld] });
  });
};

const milestone = (itemId: string, name: string, due: string | null, state: string) => ({
  itemId,
  name,
  due,
  state,
  leafCounts: { notStarted: 0, written: 0, inProgress: 0, done: 0, dropped: 0 },
  blockedLeaves: 0,
  current: false,
  release: "R1 Payments",
});

const before = large
  ? [milestone("a1", "Alpha", "2026-06-30", "done"), milestone("a2", "Private preview", "2026-09-30", "done"), milestone("a3", "Design partners", "2026-11-30", "done")]
  : [];
const after = large ? [milestone("m4", "Marketplace", "2027-10-31", "not_started"), milestone("m5", "Version 3", null, "not_started")] : [];

if (large) {
  // The seeded plan has no item for v2.1, which only the delivery answer names.
  planItems.push({ id: "m3", kind: "milestone", name: "v2.1" });
  for (const m of [...before, ...after]) planItems.push({ id: m.itemId, kind: "milestone", name: m.name, ...(m.due ? { due: m.due } : {}) });
  for (const m of before) for (let i = 0; i < 12; i += 1) feature(m.itemId, ["merged", "merged"]);
  const beta: Status[][] = [
    ["running", "merged"],
    ["awaiting_author", "waiting"],
    ["failed"],
    ["not_approved", "not_approved"],
    ["running"],
    ["ready", "waiting", "held"],
    ["ready", "ready"],
    ["waiting", "waiting"],
  ];
  beta.forEach((tasks) => feature("m1", tasks));
  for (let i = 0; i < 17; i += 1) feature("m1", i % 3 === 0 ? ["ready", "merged"] : i % 3 === 1 ? ["waiting"] : ["no_text"]);
  for (let i = 0; i < 7; i += 1) feature("m1", ["merged", "merged", "merged"]);
  for (let i = 0; i < 28; i += 1) feature("m2", ["no_text"]);
  for (let i = 0; i < 14; i += 1) feature("m3", ["no_text"]);
  for (let i = 0; i < 8; i += 1) feature("m4", ["no_text"]);
  for (let i = 0; i < 6; i += 1) feature("m5", ["no_text"]);
  for (let i = 1; i <= 8; i += 1) {
    hldFeatures.push([`PAY-${900 + i}`, `Loyalty points ${i}`, "Later"]);
    unplanned.push(`PAY-${900 + i}`);
  }
}

export const LARGE_PLAN = {
  planItems,
  factoryItems,
  hldFeatures,
  unplanned,
  before,
  after,
  /** IMQ-FR-XEJP: tasks that the brief of the day reports as merged. */
  mergedToday: factoryItems.filter((i) => i.kind === "task" && i.status === "merged").slice(-4).map((i) => i.itemId),
};
