/**
 * The words of the brief (`FFL-factory-floor.md` FFL-FR-KXTI to
 * FFL-FR-OLMZ). Pure: it reads the answer of the core and computes no state of
 * its own.
 */
import type { FactoryItem, FactoryItemStatus, GoScope } from "../../../types";
import type { FactoryBrief, OutsideMerge, RootBlocker } from "../../../types/factoryBrief";

/** FFL-FR-RLGR: a part shows this many rows before `N more`. */
export const PART_CUT = 5;

const WORD: Readonly<Record<FactoryItemStatus, string>> = {
  not_approved: "to approve",
  no_change_request: "no change request",
  shelved: "on the shelf",
  waiting: "waits",
  ready: "ready",
  held: "held",
  running: "running",
  awaiting_author: "asks you",
  failed: "failed",
  awaiting_merge: "to merge",
  merged: "merged",
  dropped: "dropped",
};

export const statusText = (status: FactoryItemStatus): string => WORD[status];

/** FFL-FR-KXTI: the counts of the headline that are not zero. */
export function headline(brief: FactoryBrief): string[] {
  const { blocks_work, approvals, merges } = brief.waits.counts;
  const parts: [number, string][] = [
    [brief.changed?.length ?? 0, "changed"],
    [brief.running.length, "running"],
    [blocks_work + approvals + merges, blocks_work + approvals + merges === 1 ? "waits for you" : "wait for you"],
    [brief.stuck.length, "stuck"],
  ];
  return parts.filter(([n]) => n > 0).map(([n, word]) => `${n} ${word}`);
}

/** FFL-FR-LFSD: what an item waits for, in words. */
export function rootText(root: RootBlocker, label: (id: string) => string): string {
  switch (root.kind) {
    case "item":
      return `waits for ${label(root.itemId)}: ${statusText(root.status)}`;
    case "external":
      return `waits for ${root.title}`;
    case "tracker_status":
      return `${label(root.itemId)} is Blocked on GitHub`;
  }
}

/** FFL-FR-LFSD: the change of an item, in words. */
export const changeText = (before: FactoryItemStatus | null, after: FactoryItemStatus): string =>
  before === null ? `new, ${statusText(after)}` : `${statusText(before)} → ${statusText(after)}`;

/** FFL-FR-OLMZ: one reminder, with the place that it opens. */
export interface ReminderRow {
  key: "gaps" | "changes" | "notes" | "shelf";
  text: string;
  itemId: string | null;
  runId: string | null;
  /** The HLD feature of a shelf entry. */
  hldFeatureId?: string;
}

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export function reminderRows(brief: FactoryBrief): ReminderRow[] {
  const r = brief.reminders;
  if (!r) return [];
  const rows: ReminderRow[] = [];
  const gaps = [
    r.unplanned > 0 && `${r.unplanned} not planned`,
    r.changedSincePlanned > 0 && `${r.changedSincePlanned} changed since planned`,
    r.offHldSpecifications > 0 && `${count(r.offHldSpecifications, "spec", "specs")} not in the HLD`,
  ].filter(Boolean);
  if (gaps.length > 0) rows.push({ key: "gaps", text: `HLD: ${gaps.join(", ")}`, itemId: null, runId: null });
  const drafts = r.changeSets.reduce((n, c) => n + c.count, 0);
  if (drafts > 0) {
    const text = `${count(drafts, "change request has", "change requests have")} no task yet`;
    rows.push({ key: "changes", text, itemId: r.changeSets[0].itemId, runId: null });
  }
  if (r.notes.length > 0) {
    const text = `${count(r.notes.length, "warning", "warnings")} of run agents to read`;
    rows.push({ key: "notes", text, itemId: r.notes[0].itemId, runId: r.notes[0].runId });
  }
  if (r.shelfDue.length > 0) {
    const first = r.shelfDue[0].target;
    const text = `${count(r.shelfDue.length, "shelf entry", "shelf entries")} to look at again`;
    rows.push({ key: "shelf", text, itemId: first.kind === "item" ? first.itemId : null, runId: null, ...(first.kind === "hld_feature" ? { hldFeatureId: first.featureId } : {}) });
  }
  return rows;
}

/** FFL-FR-VDUV: each HLD feature that the merges concern, one time. */
export const outsideFeatures = (merges: readonly OutsideMerge[]): string[] =>
  [...new Set(merges.flatMap((m) => m.featureIds))].sort();

/** FFL-FR-VDUV: the most commits that one request names. */
const REQUEST_CUT = 30;

/** FFL-FR-VDUV: the request to correct the plan. */
export function outsideRequest(merges: readonly OutsideMerge[]): string {
  const rows = merges
    .slice(0, REQUEST_CUT)
    .map((m) => `- ${m.commit} ${m.title}${m.featureIds.length > 0 ? ` (${m.featureIds.join(", ")})` : ""}`);
  const rest = merges.length > REQUEST_CUT ? [`- and ${merges.length - REQUEST_CUT} more`] : [];
  return [
    "This work merged outside the Factory. Compare the plan with it and with the specifications.",
    "Propose the corrections: close what is built, reduce what is built in part, and leave the rest.",
    "",
    ...rows,
    ...rest,
  ].join("\n");
}

/** FFL-FR-RNUD: the start of the period that the author picked, or undefined for the last visit. */
export type SincePick = "visit" | "today" | "week";

export function sinceOf(pick: SincePick, now: Date): string | undefined {
  if (pick === "visit") return undefined;
  const from = new Date(now);
  if (pick === "week") from.setDate(from.getDate() - 7);
  else from.setHours(0, 0, 0, 0);
  return instantOf(from);
}

/** An instant in the form of the core, which has no fraction of a second. */
export const instantOf = (at: Date): string => at.toISOString().replace(/\.\d+Z$/, "Z");

/** FFL-FR-LFSD: the item of a row, or null where the plan no longer holds it. */
export const itemOf = (items: readonly FactoryItem[], id: string): FactoryItem | null =>
  items.find((i) => i.itemId === id) ?? null;

/** FFL-FR-UBNR: the scope of a Go on one item: a feature with its work, or the item alone. */
export function goScopeOf(item: FactoryItem | null | undefined, itemId: string): GoScope {
  return item?.kind === "feature" ? { kind: "feature", itemId } : { kind: "items", itemIds: [itemId] };
}
