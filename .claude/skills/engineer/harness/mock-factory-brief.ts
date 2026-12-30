/**
 * The brief of the Factory (`FBR-factory-brief.md`) for the browser harness.
 * `?briefQuiet` serves a project where nothing changed, `?briefFails` refuses
 * the read, and `?briefPartial` serves parts that could not be read.
 */
import { LARGE_PLAN } from "./mock-large-plan";

type Item = Record<string, any>;

const fireBusEvent = (name: string, payload: Item) => (window as any).__fireBusEvent?.(name, payload);

const flag = (name: string) => new URLSearchParams(window.location.search).has(name);
const daysAgo = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString();

let focus: Item | null = {
  text: "Card capture and refunds are ready for the private beta by the end of the week.",
  itemIds: ["f1", "f2"],
};
let focusProposal: Item | null = flag("focusProposal")
  ? { id: "fp-1", text: "Finish payouts before the audit.", itemIds: ["f4"], agentId: "planner", commentRef: "c-1", at: daysAgo(0) }
  : null;
let lastVisit = daysAgo(3);

/** MNT contract surface: what the Maintainer did, newest first. */
export const MAINTAINER_ACTIONS: Item[] = [
  { id: "ma-3", at: daysAgo(0), kind: "hold", runId: null, itemId: "t8", cause: "event", signals: [], until: ["t7"], outcome: "done", reason: "Both tasks change the payout form. The second one starts from the merged form." },
  { id: "ma-2", at: daysAgo(0), kind: "restart", runId: "run-t7", itemId: "t7", cause: "event", signals: [], until: [], outcome: "done", reason: "The command `pnpm dev` does not end, so the turn made no step for 47 minutes. Do not start the dev server. Run the tests of the changed files." },
  { id: "ma-1", at: daysAgo(1), kind: "message", runId: "run-t7", itemId: "t7", cause: "author", signals: [], until: [], outcome: "done", reason: "Stay inside the velocity limits. The task does not ask for a new settings page." },
];

function brief(since: string | null, inbox: Item[]): Item {
  const base = {
    since: since ?? lastVisit,
    focus: focus && { text: focus.text, items: focus.itemIds.map((itemId: string) => ({ itemId, finished: false })) },
    focusProposal,
    changed: [] as Item[] | null,
    running: [] as Item[],
    waits: { counts: { blocks_work: 0, approvals: 0, merges: 0 }, first: [] as Item[] },
    stuck: [] as Item[],
    next: [] as Item[],
    outside: [] as Item[],
    maintainer: [] as Item[],
    reminders: { unplanned: 0, changedSincePlanned: 0, offHldSpecifications: 0, changeSets: [], notes: [], shelfDue: [] } as Item | null,
    setup: [] as Item[],
  };
  if (flag("briefQuiet")) return base;
  const count = (group: string) => inbox.filter((i) => i.group === group).length;
  return {
    ...base,
    changed: flag("briefPartial")
      ? null
      : [
          { itemId: "t1", before: "running", after: "awaiting_merge", at: daysAgo(0) },
          { itemId: "x1", before: "running", after: "failed", at: daysAgo(1) },
          { itemId: "t8", before: "waiting", after: "ready", at: daysAgo(1) },
          { itemId: "f5", before: "waiting", after: "not_approved", at: daysAgo(2) },
          { itemId: "t7", before: "ready", after: "running", at: daysAgo(2) },
          { itemId: "f3", before: null, after: "waiting", at: daysAgo(2) },
          ...LARGE_PLAN.mergedToday.map((itemId) => ({ itemId, before: "running", after: "merged", at: daysAgo(0) })),
        ],
    running: [{ itemId: "t7", latestRun: { runId: "run-t7", state: "working", pass: 2, phase: "work", proof: null, pullRequest: null } }],
    waits: {
      counts: { blocks_work: count("blocks_work"), approvals: count("approvals"), merges: count("merges") },
      first: inbox.slice(0, 3),
    },
    stuck: [
      { itemId: "t2", root: { kind: "item", itemId: "t1", status: "awaiting_merge" } },
      { itemId: "t5", root: { kind: "external", title: "Publish the refund API with the partial amount field", url: "https://github.com/acme/api/issues/7" } },
    ],
    next: [
      { itemId: "f2", reason: "go", inFocus: true },
      { itemId: "t8", reason: "start", inFocus: false },
      { itemId: "f5", reason: "plan", inFocus: false },
    ],
    maintainer: MAINTAINER_ACTIONS,
    outside: [
      { commit: "9d97783", title: "Group settings by topic and add a search (#244)", at: daysAgo(1), pullRequest: 244, featureIds: [] },
      { commit: "795dac6", title: "Tokenize saved cards (#243)", at: daysAgo(1), pullRequest: 243, featureIds: ["PAY-1", "PAY-3"] },
    ],
    reminders: flag("briefPartial")
      ? null
      : {
          unplanned: 1,
          changedSincePlanned: 1,
          offHldSpecifications: 2,
          changeSets: [{ itemId: "f1", count: 2 }],
          notes: [{ runId: "run-t7", noteId: "n1", itemId: "t7" }],
          shelfDue: [],
        },
    setup: ["planning", "floor", "reconcile", "architecture"].map((slot) => ({ slot, agentId: "planner" })),
  };
}

/** The commands of the brief; `undefined` for every other one. */
export function briefInvoke(cmd: string, a: Item, inbox: () => Item[]): unknown {
  switch (cmd) {
    case "get_factory_brief":
      if (flag("briefFails")) return Promise.reject({ code: "flow_invalid", message: "The plan is not valid." });
      return structuredClone(brief(a.since ?? null, inbox()));
    case "list_maintainer_actions":
      return structuredClone(MAINTAINER_ACTIONS.filter((m) => !a.runId || m.runId === a.runId));
    case "mark_factory_brief_seen":
      lastVisit = a.at;
      return null;
    case "set_factory_focus":
      focus = a.focus;
      fireBusEvent("factory-brief-changed", {});
      return structuredClone(brief(null, inbox()));
    case "decide_focus_proposal":
      if (a.decision === "accept" && focusProposal) focus = { text: focusProposal.text, itemIds: focusProposal.itemIds };
      focusProposal = null;
      fireBusEvent("factory-brief-changed", {});
      return structuredClone(brief(null, inbox()));
  }
  return undefined;
}
