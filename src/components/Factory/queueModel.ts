/**
 * The pure parts of the work queue (`WQU-work-queue.md`): the lanes of one
 * milestone, the chips with their status words, and the route of each chip.
 * The order is the order of `get_factory_state`: this file computes no order.
 */
import { featureOf, milestoneOf, type FactoryPlan } from "../../state/factoryPlan";
import type { FactoryRoute } from "../../state/factoryRoutes";
import type { FactoryItem, FactoryPriority, FactoryState, ShelfEntry } from "../../types";

export type ChipTone = "danger" | "accent" | "ok" | null;

/** WQU-FR-AOPS: one task chip. */
export interface QueueChip {
  itemId: string;
  /** The short label, `T1` in the order of its lane. */
  label: string;
  /** The name of the task in the plan. */
  name: string;
  word: string;
  tone: ChipTone;
  item: FactoryItem;
}

/** WQU-FR-MKVU / WQU-FR-TNAY: one lane. */
export interface QueueLane {
  itemId: string;
  kind: "feature" | "task" | "defect";
  name: string;
  hld: string[];
  offHld: boolean;
  scopeChanged: boolean;
  /** WQU-FR-LWBU: the feature is not approved, so the lane shows `to approve`. */
  toApprove: boolean;
  /** WQU-FR-LWBU: the count of tasks to approve in an approved feature. */
  tasksToApprove: number;
  /** WQU-FR-BQRD: GitHub reports the feature as done. The lane has no chip and no action. */
  deliveredOutside: boolean;
  chips: QueueChip[];
}

/** WQU-FR-AOPS: the tone of each status word. */
const TONE: Readonly<Record<string, ChipTone>> = {
  asks: "danger",
  failed: "danger",
  "PR open": "accent",
  "PR closed": "accent",
  "no PR": "accent",
  merged: "ok",
};

/**
 * WQU-FR-AOPS: the status word of an item. A running item reads `pass N` in
 * the work phase of its latest run and `review` in its review or proof phase
 * (FOR-FR-YIZH).
 */
export function statusWord(item: FactoryItem, labelOf: (itemId: string) => string): string {
  switch (item.status) {
    case "not_approved":
      return "to approve";
    case "no_change_request":
      return "no change request";
    case "shelved":
      return "on the shelf";
    case "waiting":
      // FOR-FR-PQUQ: a wait outside the plan never ends by work of the Factory, so it reads first.
      if (item.externalWaits.length > 0) return `waits ${item.externalWaits[0].title}`;
      if (item.blockedOnTracker) return "blocked";
      return item.waitsOn.length > 0 ? `waits ${labelOf(item.waitsOn[0])}` : "waits";
    case "ready":
      return item.waitsForSlot ? "waits for a slot" : "ready";
    case "held":
      return item.heldBy === "maintainer" ? "held by Maintainer" : "held";
    case "running":
      return runningWord(item);
    case "awaiting_author":
      return "asks";
    case "failed":
      return "failed";
    case "awaiting_merge":
      return pullRequestWord(item);
    case "merged":
      return "merged";
    case "dropped":
      return "dropped";
  }
}

/**
 * WQU-FR-AOPS: the word of an item that waits for its pull request to merge,
 * from the state of the pull request of its latest run (FOR-FR-YIZH).
 */
function pullRequestWord(item: FactoryItem): string {
  switch (item.latestRun?.pullRequest ?? null) {
    case "open":
      return "PR open";
    case "closed":
      return "PR closed";
    case "merged":
      return "merged";
    case null:
      return "no PR";
  }
}

/** WQU-FR-AOPS: the word of a running item, from the phase of its latest run. */
function runningWord(item: FactoryItem): string {
  const run = item.latestRun;
  // A running item always has a latest run. The word stays readable where it has none.
  if (!run) return "running";
  return run.phase === "work" ? `pass ${run.pass}` : "review";
}

export const toneOf = (word: string): ChipTone => TONE[word] ?? null;

/**
 * WQU-FR-PEJC: the milestone of the queue: the selected one, else the current
 * one, else none.
 */
export function queueMilestone(selected: string | null, current: string | null): string | null {
  return selected ?? current;
}

/**
 * WQU-FR-LMUC: the features of `milestoneId` that are delivered outside the
 * Factory (FOR-FR-DQWM), in plan order, for the items that `keep` accepts.
 */
export function deliveredFeatures(
  state: FactoryState,
  plan: FactoryPlan,
  milestoneId: string,
  keep: (item: FactoryItem) => boolean = () => true,
): string[] {
  const factory = new Map(state.items.map((item) => [item.itemId, item]));
  return plan.items
    .filter((p) => p.kind === "feature" && milestoneOf(plan, p.id) === milestoneId)
    .filter((p) => {
      const item = factory.get(p.id);
      return !!item && item.deliveredOutside && keep(item);
    })
    .map((p) => p.id);
}

/**
 * WQU-FR-MKVU / WQU-FR-TNAY: the lanes of `milestoneId`, in queue order.
 * WQU-FR-JGTA: a feature delivered outside the Factory has no lane, and no chip
 * of its tasks, unless `showDelivered` is on (WQU-FR-ZVNH). Then the lane comes
 * after the others, in plan order (WQU-FR-BQRD).
 */
export function lanesOf(
  state: FactoryState,
  plan: FactoryPlan,
  milestoneId: string,
  keep: (item: FactoryItem) => boolean = () => true,
  showDelivered = false,
): QueueLane[] {
  const factory = new Map(state.items.map((item) => [item.itemId, item]));
  const orderAt = new Map(state.order.map((id, i) => [id, i]));
  const milestone = plan.byId.get(milestoneId);
  const release = milestone?.release ?? null;
  const rank = (id: string) => orderAt.get(id) ?? Number.MAX_SAFE_INTEGER;

  // The tasks and defects under a feature, by feature, in queue order.
  const leavesOf = new Map<string, string[]>();
  const loose: string[] = [];
  for (const id of state.order) {
    const planItem = plan.byId.get(id);
    if (!planItem) continue;
    const inMilestone = milestoneOf(plan, id) === milestoneId;
    // WQU-FR-TNAY: a defect of the release that names no milestone.
    const ofRelease =
      planItem.kind === "defect" &&
      release !== null &&
      planItem.release === release &&
      milestoneOf(plan, id) === null;
    if (!inMilestone && !ofRelease) continue;
    const feature = featureOf(plan, id);
    if (feature) leavesOf.set(feature, [...(leavesOf.get(feature) ?? []), id]);
    else loose.push(id);
  }

  // Labels: `T<n>` in the order of each lane.
  const labels = new Map<string, string>();
  for (const ids of leavesOf.values()) ids.forEach((id, i) => labels.set(id, `T${i + 1}`));
  const labelOf = (id: string) => labels.get(id) ?? plan.byId.get(id)?.name ?? id;

  const chip = (id: string): QueueChip | null => {
    const item = factory.get(id);
    // WQU-FR-PZSF: work on the shelf leaves the lanes.
    if (!item || !keep(item) || item.deliveredOutside || item.status === "shelved") return null;
    const word = statusWord(item, labelOf);
    return { itemId: id, label: labelOf(id), name: plan.byId.get(id)?.name ?? id, word, tone: toneOf(word), item };
  };

  const features = plan.items
    .filter((p) => p.kind === "feature" && milestoneOf(plan, p.id) === milestoneId)
    .map((p, planIndex) => ({ p, planIndex, first: Math.min(...(leavesOf.get(p.id) ?? []).map(rank)) }))
    .sort((a, b) => a.first - b.first || a.planIndex - b.planIndex);

  const lanes: QueueLane[] = [];
  // WQU-FR-BQRD: the lanes of features delivered outside the Factory, in plan order.
  const delivered: QueueLane[] = [];
  for (const { p } of features) {
    const item = factory.get(p.id);
    if (!item || !keep(item)) continue;
    if (item.deliveredOutside) {
      if (showDelivered) {
        delivered.push({
          itemId: p.id,
          kind: "feature",
          name: p.name,
          hld: item.hld,
          offHld: item.offHld,
          scopeChanged: false,
          toApprove: false,
          tasksToApprove: 0,
          deliveredOutside: true,
          chips: [],
        });
      }
      continue;
    }
    if (item.status === "shelved") continue;
    const chips = (leavesOf.get(p.id) ?? []).map(chip).filter((c): c is QueueChip => c !== null);
    const approved = item.approval === "approved";
    lanes.push({
      itemId: p.id,
      kind: "feature",
      name: p.name,
      hld: item.hld,
      offHld: item.offHld,
      scopeChanged: item.approval === "scope_changed",
      toApprove: !approved,
      tasksToApprove: approved ? chips.filter((c) => c.item.approval !== "approved").length : 0,
      deliveredOutside: false,
      chips,
    });
  }
  const planOrder = new Map(plan.items.map((p, i) => [p.id, i]));
  delivered.sort((a, b) => (planOrder.get(a.itemId) ?? 0) - (planOrder.get(b.itemId) ?? 0));
  lanes.push(...delivered);
  // WQU-FR-TNAY: defects, and tasks with no feature, after the features.
  for (const id of loose) {
    const c = chip(id);
    if (!c) continue;
    lanes.push({
      itemId: id,
      kind: c.item.kind === "adhoc" ? "task" : c.item.kind,
      name: c.name,
      hld: c.item.hld,
      offHld: c.item.offHld,
      scopeChanged: c.item.approval === "scope_changed",
      toApprove: false,
      tasksToApprove: 0,
      deliveredOutside: false,
      chips: [{ ...c, label: plan.byId.get(id)?.name ?? id }],
    });
  }
  return lanes;
}

/** WQU-FR-PZSF: the entries of the shelf on `milestoneId` or on an item in it, the oldest first. */
export function shelfOf(state: FactoryState, plan: FactoryPlan, milestoneId: string): { itemId: string; name: string; entry: ShelfEntry }[] {
  return state.shelf.flatMap((entry) => {
    if (entry.target.kind !== "item") return [];
    const { itemId } = entry.target;
    if (itemId !== milestoneId && milestoneOf(plan, itemId) !== milestoneId) return [];
    return [{ itemId, name: plan.byId.get(itemId)?.name ?? itemId, entry }];
  });
}

/** WQU-FR-QVED: whether the item is ready and still needs a start of the author. */
export const needsStart = (item: FactoryItem): boolean =>
  item.status === "ready" && !item.waitsForSlot && !item.startAccepted;

/** WQU-FR-QVED: whether a Go on the lane has something to do. `drafts`: a change request of it has no task yet. */
export function laneCanGo(lane: QueueLane, drafts: boolean): boolean {
  if (lane.deliveredOutside) return false;
  if (drafts) return true;
  // A feature with no change request is work to plan.
  if (lane.toApprove) return lane.chips.some((c) => c.item.changeRequest !== null);
  return lane.tasksToApprove > 0 || lane.chips.some((c) => needsStart(c.item) || c.word === "to approve");
}

/** WQU-FR-TSFA: one ad-hoc row. It has no plan item, so it carries the name of the Factory item. */
export interface AdhocRow {
  itemId: string;
  name: string;
  /** WQU-FR-OPQG: the approval state is `scope_changed`, so the row offers **Approve again**. */
  scopeChanged: boolean;
  chip: QueueChip;
}

/**
 * WQU-FR-TSFA: the ad-hoc rows, in queue order, whatever milestone is selected.
 * An item of the queue order that is no ad-hoc item is no row. An ad-hoc item
 * that the order does not name follows the others, in the order of the state.
 */
export function adhocRows(state: FactoryState, keep: (item: FactoryItem) => boolean = () => true): AdhocRow[] {
  const adhoc = state.items.filter((item) => item.kind === "adhoc" && keep(item));
  const orderAt = new Map(state.order.map((id, i) => [id, i]));
  const rank = (id: string) => orderAt.get(id) ?? Number.MAX_SAFE_INTEGER;
  return adhoc
    .map((item, at) => ({ item, at }))
    .sort((a, b) => rank(a.item.itemId) - rank(b.item.itemId) || a.at - b.at)
    .map(({ item }) => {
      const word = statusWord(item, (id) => id);
      const name = item.name ?? item.itemId;
      return {
        itemId: item.itemId,
        name,
        scopeChanged: item.approval === "scope_changed",
        chip: { itemId: item.itemId, label: item.itemId, name, word, tone: toneOf(word), item },
      };
    });
}

/** The latest run id of an item, or null. */
const latestRunOf = (item: FactoryItem): string | null => item.runs[item.runs.length - 1] ?? null;

/**
 * WQU-FR-IURY: the surface that the chip of an ad-hoc row opens, on the terms
 * of WQU-FR-KKBS. `to approve` opens nothing (WQU-FR-OPQG). An ad-hoc item has
 * no change request tab, so a row with no run opens nothing.
 */
export function adhocRoute(chip: QueueChip): FactoryRoute | null {
  if (chip.word === "to approve") return null;
  if (latestRunOf(chip.item) === null) return null;
  return chipRoute(chip);
}

/** WQU-FR-KKBS: the surface that a chip opens. */
export function chipRoute(chip: QueueChip): FactoryRoute {
  const latestRun = latestRunOf(chip.item);
  switch (chip.word) {
    case "to approve":
      return { kind: "change_request", itemId: chip.itemId };
    case "asks":
      return { kind: "run", runId: latestRun, view: "question" };
    case "failed":
      return { kind: "run", runId: latestRun, view: "failure" };
    case "PR open":
    case "PR closed":
    case "no PR":
      return { kind: "merge", itemId: chip.itemId, runId: latestRun };
    default:
      return latestRun
        ? { kind: "run", runId: latestRun, view: "run" }
        : { kind: "change_request", itemId: chip.itemId };
  }
}

const PRIORITIES: readonly FactoryPriority[] = ["low", "normal", "high"];

/**
 * WQU-FR-XQVZ: a keyboard move sets a priority one step up or down. Null where
 * the item is already at the end of the scale.
 */
export function movedPriority(current: FactoryPriority, direction: "up" | "down"): FactoryPriority | null {
  const at = PRIORITIES.indexOf(current) + (direction === "up" ? 1 : -1);
  return at >= 0 && at < PRIORITIES.length ? PRIORITIES[at] : null;
}
