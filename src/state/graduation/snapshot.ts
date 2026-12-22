/**
 * The steps of one turn, from its milestone snapshots
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-AVJR, RTL-FR-MQEN,
 * RTL-FR-UHIU, RTL-FR-EUKG, RTL-FR-COWN;
 * `../../../specifications/tools/MLT-milestone-tool.md` MLT-FR-QXAY,
 * MLT-FR-VPVS).
 *
 * The executor writes each state of the milestone tool as one JSON line. A
 * snapshot is a description for the author and decides nothing about a run.
 */

/** MLT-FR-WCYX: the status of a milestone or of an item. */
export type StepStatus = "pending" | "in_progress" | "done" | "skipped";

/** MLT-FR-MHVS: one item of a milestone. */
export interface TurnItem {
  title: string;
  status: StepStatus;
  /** When it got its status, in epoch milliseconds. */
  sinceMs: number | null;
  /** The IDs of the findings and the conflicts that it settles. */
  addresses: string[];
}

/** One milestone with its items. */
export interface TurnMilestone {
  title: string;
  status: StepStatus;
  sinceMs: number | null;
  items: TurnItem[];
}

/** The whole state of a turn's milestones, as one snapshot gives it. */
export interface TurnSteps {
  /** MLT-FR-UIQI: 0 for a snapshot of schema 1. */
  revision: number;
  planChange: string | null;
  milestones: TurnMilestone[];
  /** What the agent said it does, or null. */
  now: string | null;
}

/** MLT-FR-VPVS: the newest snapshot schema this build reads. */
export const SNAPSHOT_SCHEMA = 2;

const STATUSES: readonly unknown[] = ["pending", "in_progress", "done", "skipped"];

type Fields = Record<string, unknown>;

function fieldsOf(value: unknown): Fields | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Fields)
    : null;
}

function lineOf(value: unknown): string | null {
  return typeof value === "string" && value.trim() !== "" ? value : null;
}

/** The title, the status and the time of a milestone or an item, or null. */
function stepOf(fields: Fields | null) {
  if (!fields) return null;
  const title = lineOf(fields.title);
  if (title === null || !STATUSES.includes(fields.status)) return null;
  const parsed = typeof fields.since === "string" ? Date.parse(fields.since) : Number.NaN;
  return {
    title,
    status: fields.status as StepStatus,
    sinceMs: Number.isNaN(parsed) ? null : parsed,
  };
}

function itemOf(value: unknown): TurnItem | null {
  const fields = fieldsOf(value);
  const step = stepOf(fields);
  if (!fields || !step) return null;
  const addresses = fields.addresses ?? [];
  if (!Array.isArray(addresses) || !addresses.every((id) => typeof id === "string")) return null;
  return { ...step, addresses: addresses as string[] };
}

/**
 * RTL-FR-COWN, MLT-FR-VPVS: the steps a summary gives, or null where it is no
 * snapshot that this build reads, or holds no milestone.
 */
export function stepsFromSnapshot(summary: string): TurnSteps | null {
  let value: unknown;
  try {
    value = JSON.parse(summary);
  } catch {
    return null;
  }
  const record = fieldsOf(value);
  if (!record || record.event !== "milestones" || !Array.isArray(record.milestones)) return null;
  const schema = record.schema ?? 1;
  if (typeof schema !== "number" || schema > SNAPSHOT_SCHEMA) return null;
  const milestones: TurnMilestone[] = [];
  for (const entry of record.milestones as unknown[]) {
    const fields = fieldsOf(entry);
    const step = stepOf(fields);
    const listed = fields?.items ?? [];
    if (!step || !Array.isArray(listed)) return null;
    const items = listed.map(itemOf);
    if (items.includes(null)) return null;
    milestones.push({ ...step, items: items as TurnItem[] });
  }
  if (milestones.length === 0) return null;
  return {
    revision: typeof record.revision === "number" ? record.revision : 0,
    planChange: lineOf(record.plan_change),
    milestones,
    now: lineOf(record.now),
  };
}

/** GRU-FR-NPQY: the `now` line of a snapshot, or null. */
export function nowOfSnapshot(summary: string): string | null {
  return stepsFromSnapshot(summary)?.now ?? null;
}

/** RTL-FR-MQEN: what one step shows. */
export type StepState =
  | "waiting"
  | "active"
  | "done"
  | "skipped"
  | "asked"
  | "not_started"
  | "not_finished";

/** RTL-FR-MQEN: the state of a step, in a turn that works or in one that ended. */
export function stepState(status: StepStatus, live: boolean): StepState {
  switch (status) {
    case "done":
      return "done";
    case "skipped":
      return "skipped";
    case "in_progress":
      return live ? "active" : "not_finished";
    case "pending":
      return live ? "waiting" : "not_started";
  }
}

/** RTL-FR-MQEN: the state in words. */
export function stepStateLabel(state: StepState): string {
  switch (state) {
    case "not_started":
      return "not started";
    case "not_finished":
      return "not finished";
    // RTL-FR-NXED: the step that a question stands at.
    case "asked":
      return "asked here";
    default:
      return state;
  }
}

/** RTL-FR-AVJR: how many steps stand in each status. A skipped one is in none. */
export interface StepCounts {
  done: number;
  active: number;
  waiting: number;
  total: number;
}

function countOf(statuses: readonly StepStatus[]): StepCounts {
  const of = (status: StepStatus) => statuses.filter((held) => held === status).length;
  const counts = { done: of("done"), active: of("in_progress"), waiting: of("pending") };
  return { ...counts, total: counts.done + counts.active + counts.waiting };
}

/** RTL-FR-AVJR: the steps of a turn: each item, and each milestone with no item. */
export function countSteps(steps: TurnSteps): StepCounts {
  return countOf(
    steps.milestones.flatMap((milestone) =>
      milestone.items.length > 0 ? milestone.items.map((item) => item.status) : [milestone.status],
    ),
  );
}

/** RTL-FR-GJOL: the items of one milestone. */
export function countItems(milestone: TurnMilestone): StepCounts {
  return countOf(milestone.items.map((item) => item.status));
}

/** RTL-FR-GJOL: whether every item of a milestone is done or skipped. */
export function itemsSettled(milestone: TurnMilestone): boolean {
  return (
    milestone.items.length > 0 &&
    milestone.items.every((item) => item.status === "done" || item.status === "skipped")
  );
}

/** RTL-FR-UHIU: the longest list that shows every milestone without a fold. */
export const FOLD_ABOVE = 8;

/**
 * RTL-FR-UHIU: how many milestones at the start of a long list fold into one
 * row: the done and skipped ones before the first that is neither.
 */
export function foldedCount(milestones: readonly TurnMilestone[]): number {
  if (milestones.length <= FOLD_ABOVE) return 0;
  const first = milestones.findIndex((m) => m.status !== "done" && m.status !== "skipped");
  return first < 0 ? milestones.length : first;
}

/** Where the active step of a turn stands: a milestone, or one of its items. */
export interface StepPlace {
  milestone: number;
  item: number | null;
}

/** RTL-FR-BEPU: the first active item, else the first active milestone, else null. */
export function activePlace(steps: TurnSteps): StepPlace | null {
  for (const [milestone, entry] of steps.milestones.entries()) {
    const item = entry.items.findIndex((held) => held.status === "in_progress");
    if (item >= 0) return { milestone, item };
  }
  const milestone = steps.milestones.findIndex((held) => held.status === "in_progress");
  return milestone < 0 ? null : { milestone, item: null };
}

/** RTL-FR-LILR: the first item that addresses `id`, or null. */
export function placeAddressing(steps: TurnSteps, id: string): StepPlace | null {
  for (const [milestone, entry] of steps.milestones.entries()) {
    const item = entry.items.findIndex((held) => held.addresses.includes(id));
    if (item >= 0) return { milestone, item };
  }
  return null;
}

/** RTL-FR-EUKG: one step of the revision before that is gone. */
export interface DroppedStep {
  title: string;
  /** The title of its milestone, or null for a milestone. */
  milestone: string | null;
}

/** RTL-FR-EUKG: what the newest revision changed. */
export interface RevisionMarks {
  isNew: (title: string) => boolean;
  dropped: DroppedStep[];
}

function titlesOf(steps: TurnSteps): Set<string> {
  return new Set(
    steps.milestones.flatMap((m) => [m.title, ...m.items.map((item) => item.title)]),
  );
}

/** RTL-FR-EUKG: the marks of `newest` against the revision before it. */
export function revisionMarks(newest: TurnSteps, before: TurnSteps): RevisionMarks {
  const now = titlesOf(newest);
  const then = titlesOf(before);
  const dropped: DroppedStep[] = [];
  const add = (title: string, milestone: string | null) => {
    // A title that stood twice is shown once.
    if (!now.has(title) && !dropped.some((held) => held.title === title)) {
      dropped.push({ title, milestone });
    }
  };
  for (const milestone of before.milestones) {
    add(milestone.title, null);
    for (const item of milestone.items) add(item.title, milestone.title);
  }
  return { isNew: (title) => !then.has(title), dropped };
}
