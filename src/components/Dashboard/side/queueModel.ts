/**
 * The pure parts of the implementation queue (`IMQ-implementation-queue.md`):
 * what runs, what is approved and comes next, and what waits for the author. It
 * computes no order: the rows keep the order of the core.
 */
import { featureOf, milestoneOf, type FactoryPlan } from "../../../state/factoryPlan";
import type { DeliveryMilestones, FactoryItem, FactoryLatestRun, FactoryState, HldIndex } from "../../../types";
import type { FactoryBrief } from "../../../types/factoryBrief";
import { featureComponents, inComponent } from "../../Factory/factoryModel";
import { markOf, type MarkKind } from "../line/projectLineModel";

export interface QueueRow {
  itemId: string;
  name: string;
  /** IMQ-FR-ULZM: the feature and the milestone, where the plan has them. */
  place: string;
  mark: MarkKind;
  next: string;
}

export interface WorkQueueModel {
  running: QueueRow[];
  next: QueueRow[];
  /** IMQ-FR-KWXD: the counts that are more than zero, in words. */
  waits: string[];
}

export interface WorkQueueInput {
  state: FactoryState | null;
  plan: FactoryPlan | null;
  milestones: DeliveryMilestones | null;
  index: HldIndex | null;
  component: string | null;
}

const LEAVES = new Set(["task", "defect", "adhoc"]);
const PHASES: Record<FactoryLatestRun["phase"], string> = { work: "builds", review: "review", proof: "proof" };
/** IMQ-FR-LRHZ: approved and not started. */
const NEXT = new Set<FactoryItem["status"]>(["ready", "waiting", "held"]);

/** The tasks, defects, and ad-hoc items of the component, in queue order. */
function leavesOf({ state, index, component }: WorkQueueInput): FactoryItem[] {
  const components = featureComponents(index);
  const position = new Map((state?.order ?? []).map((id, at) => [id, at]));
  const at = (item: FactoryItem) => position.get(item.itemId) ?? Number.MAX_SAFE_INTEGER;
  return (state?.items ?? [])
    .filter((i) => LEAVES.has(i.kind) && i.status !== "dropped" && inComponent(i.linked, component, components))
    .sort((a, b) => at(a) - at(b));
}

function rowsOf(input: WorkQueueInput) {
  const { state, plan, milestones } = input;
  const byId = new Map((state?.items ?? []).map((i) => [i.itemId, i]));
  const nameOf = (id: string) => plan?.byId.get(id)?.name ?? byId.get(id)?.name ?? id;
  const milestoneName = (id: string) => milestones?.milestones.find((m) => m.itemId === id)?.name ?? nameOf(id);
  return (item: FactoryItem): QueueRow => {
    const feature = plan ? featureOf(plan, item.itemId) : null;
    const milestone = plan ? milestoneOf(plan, item.itemId) : null;
    const { kind, next } = markOf(item, nameOf);
    return {
      itemId: item.itemId,
      name: nameOf(item.itemId),
      place: [feature ? nameOf(feature) : null, milestone ? milestoneName(milestone) : null].filter(Boolean).join(" · "),
      mark: kind,
      next,
    };
  };
}

/** IMQ-FR-IKVE: `pass N · builds`, or `merges when green`. */
function runningWords(item: FactoryItem, next: string): string {
  if (item.status !== "running" || !item.latestRun) return next;
  return `pass ${item.latestRun.pass} · ${PHASES[item.latestRun.phase]}`;
}

export function workQueue(input: WorkQueueInput): WorkQueueModel {
  const leaves = leavesOf(input);
  const row = rowsOf(input);
  const running: QueueRow[] = [];
  const next: QueueRow[] = [];
  const counts = { approve: 0, merge: 0, failed: 0, ask: 0 };
  for (const item of leaves) {
    const made = row(item);
    if (made.mark === "agent") running.push({ ...made, next: runningWords(item, made.next) });
    else if (NEXT.has(item.status)) next.push(made);
    else if (made.mark === "failed") counts.failed += 1;
    else if (made.next === "approve it") counts.approve += 1;
    else if (made.next === "merge it") counts.merge += 1;
    else if (made.next === "answer it") counts.ask += 1;
  }
  const components = featureComponents(input.index);
  const kept = (featureId: string) => {
    const linked = input.state?.items.find((i) => i.itemId === featureId)?.linked ?? [];
    return inComponent(linked, input.component, components);
  };
  // A task that is not in the plan waits for its approval too.
  counts.approve += (input.state?.unpublished ?? []).filter((u) => u.itemId === null && kept(u.featureId ?? "")).length;
  const words: [number, string][] = [
    [counts.approve, "to approve"],
    [counts.merge, "to merge"],
    [counts.failed, "failed"],
    [counts.ask, counts.ask === 1 ? "asks you" : "ask you"],
  ];
  return { running, next, waits: words.filter(([n]) => n > 0).map(([n, w]) => `${n} ${w}`) };
}

/** IMQ-FR-XEJP: the items that the brief of the day reports as merged, each one time. */
export function mergedRows(input: WorkQueueInput, brief: FactoryBrief | null): QueueRow[] {
  const merged = new Set((brief?.changed ?? []).filter((c) => c.after === "merged").map((c) => c.itemId));
  const row = rowsOf(input);
  return leavesOf(input)
    .filter((item) => merged.has(item.itemId))
    .map((item) => ({ ...row(item), next: "" }));
}

/** The start of the local day of `now`, as the core takes an instant. */
export const startOfDay = (now: Date): string => new Date(now.getFullYear(), now.getMonth(), now.getDate()).toISOString();
