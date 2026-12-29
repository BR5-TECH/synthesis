/**
 * The pure parts of the run tab (`FRT-factory-run-tab.md`): the rows of the
 * runs rail and of the Waiting group, the failure view, and
 * the words of the cost gate. The tab adds no state to a run: each word here
 * comes from the run record or the Factory state.
 */
import { featureOf, milestoneOf, type FactoryPlan } from "../../../state/factoryPlan";
import {
  checksNotPassedRestOf,
  failureStatement,
  planRestOf,
  totalTimeLimitRestOf,
} from "../../../state/graduation";
import type { FactoryItem, FactoryState, GraduationRun, Spend } from "../../../types";
import { pausedBy, formatMoney, formatTokens } from "../factoryModel";
import { isDoneState } from "../../../types/graduation";

/** FRT-FR-RXBH: the badge of a rail row. */
export type RailBadge = "asks you" | "working" | "reviewing" | "proving" | "failed" | "pull request";

export function railBadge(run: GraduationRun, item: FactoryItem | null): RailBadge {
  if (item?.status === "awaiting_merge" || isDoneState(run.state)) return "pull request";
  switch (run.state) {
    case "awaiting_author":
    case "blocked":
    case "interrupted":
      return "asks you";
    case "reviewing":
      return "reviewing";
    case "proving":
      return "proving";
    case "failed":
      return "failed";
    default:
      return "working";
  }
}

/** The tone class of a rail badge, in the tones of GRU. */
export function railBadgeClass(badge: RailBadge): string {
  switch (badge) {
    case "asks you":
    case "failed":
      return "badge badge--danger";
    case "pull request":
      return "badge badge--accent";
    default:
      return "badge badge--live";
  }
}

/** The phase of a run in one word. */
function phaseOf(run: GraduationRun): string {
  switch (run.state) {
    case "working":
      return "work";
    case "reviewing":
      return "review";
    case "proving":
      return "proof";
    case "queued":
      return "queued";
    case "waiting":
    case "completed":
      return "done";
    default:
      return run.checkpoint?.resumePart === "review" ? "review" : "work";
  }
}

/** A span of time, short: `12 min`, `3 h`, `2 d`. */
export function spanOf(fromIso: string, now: Date): string {
  const at = new Date(fromIso).getTime();
  if (Number.isNaN(at)) return "";
  const minutes = Math.max(0, Math.floor((now.getTime() - at) / 60_000));
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 60 * 24) return `${Math.floor(minutes / 60)} h`;
  return `${Math.floor(minutes / (60 * 24))} d`;
}

/** FRT-FR-RXBH: `pass N · <phase> · <time in phase>`. */
export function railLine(run: GraduationRun, now: Date): string {
  const history = run.observability?.stageHistory ?? [];
  const since = history[history.length - 1]?.at ?? run.updatedAt;
  const time = spanOf(since, now);
  return [`pass ${Math.max(1, run.checkpoint?.pass ?? 1)}`, phaseOf(run), time].filter(Boolean).join(" · ");
}

/** One row of the runs rail. */
export interface RailRow {
  item: FactoryItem;
  run: GraduationRun;
}

/**
 * Whether an item is in the milestone of the rail. A null milestone holds the
 * items of no milestone. An ad-hoc item has no milestone, so it is in each rail
 * (FRT-FR-AHWO).
 */
const inMilestone = (plan: FactoryPlan | null, item: FactoryItem, milestone: string | null) =>
  item.kind === "adhoc" || (plan ? milestoneOf(plan, item.itemId) : null) === milestone;

/**
 * FRT-FR-VPNQ: the Factory runs of one milestone, the latest run of each item,
 * in queue order. A run that ended and waits for no merge is not listed, but
 * the run of the tab always is.
 */
export function railRows(
  state: FactoryState,
  plan: FactoryPlan | null,
  milestone: string | null,
  runs: ReadonlyMap<string, GraduationRun>,
  keep: string | null,
): RailRow[] {
  const byId = new Map(state.items.map((i) => [i.itemId, i]));
  const rows: RailRow[] = [];
  for (const id of state.order) {
    const item = byId.get(id);
    if (!item || item.runs.length === 0 || !inMilestone(plan, item, milestone)) continue;
    const run = runs.get(item.runs[item.runs.length - 1]);
    if (!run) continue;
    const ended = run.state === "discarded" || (run.state === "completed" && item.status !== "awaiting_merge");
    if (ended && run.id !== keep) continue;
    rows.push({ item, run });
  }
  return rows;
}

/** One row of the Waiting group. */
export interface WaitingRow {
  item: FactoryItem;
  badge: "held" | `held by ${string}` | "blocked" | "paused" | "ready";
  reason: string;
}

/** FRT-FR-TTJR: the items of the milestone that wait, each with its reason in words. */
export function waitingRows(
  state: FactoryState,
  plan: FactoryPlan | null,
  milestone: string | null,
  label: (id: string) => string,
  /** The nickname of the default agent, which can hold a task. */
  agentName: string,
): WaitingRow[] {
  const byId = new Map(state.items.map((i) => [i.itemId, i]));
  const rows: WaitingRow[] = [];
  for (const id of state.order) {
    const item = byId.get(id);
    if (!item || !inMilestone(plan, item, milestone)) continue;
    if (item.status === "held") {
      const until = item.heldFor[0] ?? item.waitsOn[0];
      rows.push({ item, badge: item.heldBy === "maintainer" ? `held by ${agentName}` : "held", reason: until ? `starts after ${label(until)} merges` : "held" });
    } else if (item.status === "waiting") {
      rows.push({ item, badge: "blocked", reason: item.waitsOn[0] ? `waits for ${label(item.waitsOn[0])}` : "waits" });
    } else if (item.waitsForSlot) {
      rows.push({ item, badge: "ready", reason: "waits for a slot" });
    } else if (item.status === "ready" && state.paused) {
      rows.push({ item, badge: "paused", reason: `paused by ${pausedBy(state.paused.reason)}` });
    }
  }
  return rows;
}

/**
 * FRT-FR-VESF: a run that rests in `awaiting_author` because the pass budget
 * was spent: no question, no blocker, and none of the rests that spend no pass.
 */
export function budgetSpent(run: GraduationRun): boolean {
  return (
    run.state === "awaiting_author" &&
    !run.escalation &&
    !run.blocker &&
    totalTimeLimitRestOf(run) === null &&
    checksNotPassedRestOf(run) === null &&
    planRestOf(run) === null
  );
}

/** FRT-FR-AYNV, DCC-FR-QYYU: what the task does after its run is discarded. */
export const afterDiscard = (run: GraduationRun): string =>
  run.sentBackFromRunId ? "The task then waits for its merge again." : "The task then waits until you start it again.";

/** FRT-FR-VESF: whether the failure view shows in place of the live output. */
export const showsFailure = (run: GraduationRun): boolean => run.state === "failed" || budgetSpent(run);

/** FRT-FR-BJFY / FRT-FR-AHWO: the label of the tab. An ad-hoc item adds the mark `off-HLD`. */
export function tabLabel(cite: string, run: GraduationRun | null, offHld = false): string {
  const base = `Run ${cite}${offHld ? " · off-HLD" : ""}`.trim();
  return run && showsFailure(run) ? `${base} · failed` : base;
}

/** FRT-FR-PZXM: the headline of the failure view. */
export function failureHeadline(run: GraduationRun, waiting: readonly string[]): string {
  const why =
    run.state === "failed" ? `The run failed. ${failureStatement(run)}` : "The review did not end inside the pass budget.";
  const tasks =
    waiting.length === 0
      ? "No task waits for it."
      : `${waiting.length} ${waiting.length === 1 ? "task waits" : "tasks wait"}: ${waiting.join(", ")}.`;
  return `${why} The work stays on its branch. Nothing is merged. ${tasks} Other runs continue.`;
}

/** FRT-FR-PZXM: the tasks that wait for an item. */
export function waitersOf(state: FactoryState, itemId: string): string[] {
  return state.items.filter((i) => i.waitsOn.includes(itemId) || i.heldFor.includes(itemId)).map((i) => i.itemId);
}

/** FRT-FR-HQHM: the words of the cost gate. */
export function costGateLine(spend: Spend, scopeName: string, inFlight: number): string {
  const tokens = spend.tokens.input + spend.tokens.output;
  const limit = spend.limit;
  const spent = spend.money !== null ? formatMoney(spend.money) : formatTokens(tokens);
  const limitText = [
    limit?.money != null ? formatMoney(limit.money) : null,
    limit?.tokens != null ? formatTokens(limit.tokens) : null,
  ]
    .filter((p): p is string => p !== null)
    .join(" and ");
  return (
    `Cost gate: ${scopeName} has spent ${spent} of its ${limitText || "set"} limit. ` +
    `${formatTokens(tokens)} so far. New runs are paused. ` +
    `${inFlight} ${inFlight === 1 ? "run in flight continues" : "runs in flight continue"}.`
  );
}

/** The feature of an item, for the Re-plan route of FRT-FR-TEHT. */
export const featureOfItem = (plan: FactoryPlan | null, itemId: string): string =>
  (plan ? featureOf(plan, itemId) : null) ?? itemId;
