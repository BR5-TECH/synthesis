/**
 * The pure parts of the batch decision (`BTD-batch-decision.md`): the title,
 * the autonomy line, the Starts cell, the hold list of the start, and the
 * words of the primary action and of each refusal. Every number is a count or
 * a sum that the backend reported; nothing here estimates.
 */
import { graduationErrorMessage } from "../../../state/graduation/messages";
import { pausedBy } from "../factoryModel";
import type {
  FactoryHold,
  FactoryItem,
  FactoryLevel,
  FactoryPause,
  GraduationCapacity,
  Spend,
  StartResult,
} from "../../../types";
import type { Overlap } from "./tabModel";

/** BTD-FR-UKLN. */
export function batchTitle(count: number, oneTitle: string | null): string {
  return count === 1 && oneTitle ? `Start ${oneTitle}?` : `Start ${count} approved change requests?`;
}

const LEVEL_WORDS: Readonly<Record<FactoryLevel, string>> = {
  step: "Step by step",
  batch: "Batch",
  next_gate: "Run to next gate",
};

/** BTD-FR-UXFX: the autonomy line. */
export function autonomyLine(level: FactoryLevel, count: number): string {
  if (level === "step" && count > 1) {
    return "Autonomy: Batch for this decision only. The project stays at Step by step.";
  }
  return `Autonomy: ${LEVEL_WORDS[level]}.`;
}

/** The key of one overlap, for the hold choice of the author. */
export const overlapKey = (o: Overlap): string => `${o.a}>${o.b}`;

/** BTD-FR-TGXF: the choice of one overlap. Hold is the default. */
export type HoldChoice = "hold" | "run";

/** BTD-FR-TGXF / BTD-FR-VGSF: the `hold` list of the start. */
export function holdList(overlaps: readonly Overlap[], choices: ReadonlyMap<string, HoldChoice>): FactoryHold[] {
  const until = new Map<string, string[]>();
  for (const o of overlaps) {
    if ((choices.get(overlapKey(o)) ?? "hold") !== "hold") continue;
    const list = until.get(o.b) ?? [];
    if (!list.includes(o.a)) list.push(o.a);
    until.set(o.b, list);
  }
  return [...until.entries()].map(([itemId, list]) => ({ itemId, until: list }));
}

/** BTD-FR-VGSF: what a start did, in words. An item past the free slots is accepted and starts later. */
export function startedWords(result: StartResult): string {
  const { length: started } = result.started;
  const queued = result.queued?.length ?? 0;
  const now = `${started} ${started === 1 ? "run" : "runs"} started`;
  if (queued === 0) return now;
  const later = `${queued} ${queued === 1 ? "starts" : "start"} when a slot is free`;
  return started === 0 ? later : `${now}, ${later}`;
}

/** The free slots of the project, or null where the limit is `unlimited` or not read. */
export function freeSlots(capacity: GraduationCapacity | null): number | null {
  if (!capacity || capacity.limit === "unlimited") return null;
  return Math.max(0, capacity.limit - capacity.inUse);
}

/**
 * BTD-FR-MICJ: the Starts cell of each row. A held row reads `held`, a row that
 * waits on another reads `after <task> merges`, and a row that starts now reads
 * `now`, or `when a slot is free` past the free slots.
 */
export function startsCells(
  rows: readonly FactoryItem[],
  held: ReadonlySet<string>,
  free: number | null,
  label: (id: string) => string,
): Map<string, string> {
  const cells = new Map<string, string>();
  let starting = 0;
  for (const item of rows) {
    if (held.has(item.itemId) || item.status === "held") {
      cells.set(item.itemId, "held");
    } else if (item.waitsOn.length > 0 || item.status === "waiting") {
      cells.set(item.itemId, item.waitsOn.length > 0 ? `after ${label(item.waitsOn[0])} merges` : "waits");
    } else {
      starting += 1;
      cells.set(item.itemId, free !== null && starting > free ? "when a slot is free" : "now");
    }
  }
  return cells;
}

/** BTD-FR-YIZK: the primary action. */
export function primaryLabel(count: number, heldCount: number): string {
  if (count === 1) return "Start";
  const now = count - heldCount;
  return heldCount > 0 ? `Start ${now} now, hold ${heldCount}` : `Start ${now} now`;
}

/** BTD-FR-IPIW: the line of a paused Factory. */
export function pausedLine(pause: FactoryPause): string {
  return `New runs are paused by ${pausedBy(pause.reason)}.`;
}

/** BTD-FR-SCMZ: the line of a reached limit. */
export function limitLine(spend: Spend, scopeName: string): string {
  const limit = spend.limit;
  const parts = [
    limit?.money != null ? `$${limit.money.toFixed(2)}` : null,
    limit?.tokens != null ? `${limit.tokens} tokens` : null,
  ].filter((p): p is string => p !== null);
  return `${scopeName} reached its limit${parts.length > 0 ? ` of ${parts.join(" and ")}` : ""}. New runs do not start.`;
}

/**
 * BTD-FR-XZFB: a refusal of one item, in words. FOR-FR-OEMA refuses an item
 * that is not `ready` with its status, and each item with `paused` or `cost_gate`.
 */
export function refusalWords(reason: string): string {
  switch (reason) {
    case "paused":
      return "New runs are paused.";
    case "cost_gate":
      return "A cost limit of its milestone or release is reached.";
    case "not_approved":
      return "The change request is not approved.";
    case "no_change_request":
      return "The task has no change request.";
    case "waiting":
      return "The task waits for another task to merge.";
    case "held":
      return "The task is held.";
    case "running":
    case "awaiting_author":
      return "The task has a run already.";
    case "failed":
      return "The last run of the task failed. Restart it from its run tab.";
    case "awaiting_merge":
    case "merged":
      return "The work of the task is done.";
    case "dropped":
      return "The task was dropped from the plan.";
    case "shelved":
      return "The task is on the shelf.";
    case "unknown_item":
      return "The task is not in the plan any more.";
    case "base_diverged":
      return "Your branch and its remote branch both have new commits. Pull, then start again.";
    default: {
      // The run queue refused the start: its own words, where it has them.
      const words = graduationErrorMessage(reason);
      return words === reason ? `The start was refused (${reason}).` : words;
    }
  }
}
