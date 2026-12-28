/**
 * The pure parts of the project line (`PRL-project-line.md`): its stops, the
 * marks of each feature, and the words that stand at them. Each function reads
 * the answers of the loaders. It computes no order and no forecast.
 */
import { milestoneOf, type FactoryPlan } from "../../../state/factoryPlan";
import type {
  DeliveryMilestones,
  FactoryItem,
  FactoryState,
  HldGaps,
  HldIndex,
  InboxItem,
  TaskCoverage,
} from "../../../types";
import { featureComponents, inComponent } from "../../Factory/factoryModel";

/** PRL-FR-PFQB: the kinds of a mark. */
export type MarkKind = "merged" | "you" | "agent" | "waits" | "failed" | "none";

/** PRL-FR-SMRG: one mark, which is one task. */
export interface TaskMark {
  /** The plan item or the ad-hoc item. A change request with no task has the id of its draft. */
  id: string;
  /** The item of the Factory, or null for a change request with no task. */
  itemId: string | null;
  name: string;
  kind: MarkKind;
  /** WQU-FR-VPYW: what is next, in words. */
  next: string;
}

export interface LineFeature {
  /** The plan feature, the HLD feature, or the group of other work. */
  id: string;
  kind: "feature" | "hld_feature" | "other";
  name: string;
  marks: TaskMark[];
  merged: number;
  /** PRL-FR-HFVU: the short state in words, and the kind that gives its tone. */
  words: string;
  tone: MarkKind;
  /** PRL-FR-AOUG. */
  outside: boolean;
  /** PRL-FR-VMGU: the text changed after the plan, or the feature has no plan. */
  gap: "changed" | "unplanned" | null;
  /** PRL-FR-VIAO: the task coverage of the feature is old. */
  coverageOld: boolean;
}

export interface LineMilestone {
  id: string;
  name: string;
  due: string | null;
  release: string | null;
  current: boolean;
  merged: number;
  total: number;
  features: LineFeature[];
}

export interface ProjectLineModel {
  /** PRL-FR-DSEZ: nothing exists yet: no HLD file and no plan. */
  empty: boolean;
  hld: { files: string[]; features: number; unplanned: number; changed: number };
  /** PRL-FR-FZXI: the finished milestones before the current one, folded. */
  done: LineMilestone[];
  milestones: LineMilestone[];
  /** Features of the HLD that no milestone holds (PRL-FR-VMGU). */
  loose: LineFeature[];
}

const LEAVES = new Set(["task", "defect", "adhoc"]);

/** The items of the inbox that wait for the author, by item id. */
export function waitingItems(inbox: readonly InboxItem[] | null): ReadonlySet<string> {
  const ids = new Set<string>();
  for (const item of inbox ?? []) {
    if (item.itemId) ids.add(item.itemId);
    item.go?.approves.forEach((id) => ids.add(id));
    item.go?.starts.forEach((id) => ids.add(id));
  }
  return ids;
}

/** FMR: a merge that needs the author. A green pull request merges alone under the other rule. */
export function mergeNeedsAuthor(item: FactoryItem): boolean {
  if (!item.merge) return true;
  if (item.merge.state === "not_green") return true;
  return item.merge.state === "green" && item.merge.rule === "ask";
}

/** PRL-FR-SAQH / WQU-FR-VPYW: the kind of the mark of an item, and what is next. */
export function markOf(item: FactoryItem, nameOf: (id: string) => string): { kind: MarkKind; next: string } {
  switch (item.status) {
    case "merged":
      return { kind: "merged", next: "merged" };
    case "failed":
      return { kind: "failed", next: "decide" };
    case "awaiting_author":
      return { kind: "you", next: "answer it" };
    case "awaiting_merge":
      return mergeNeedsAuthor(item) ? { kind: "you", next: "merge it" } : { kind: "agent", next: "merges when green" };
    case "running":
      return { kind: "agent", next: item.latestRun ? `pass ${item.latestRun.pass}` : "runs" };
    case "not_approved":
      return item.changeRequest ? { kind: "you", next: "approve it" } : { kind: "none", next: "no change request yet" };
    case "no_change_request":
      return { kind: "none", next: "no change request yet" };
    case "ready":
      if (item.waitsForSlot) return { kind: "waits", next: "waits for a free slot" };
      return item.startAccepted || item.level === "next_gate"
        ? { kind: "waits", next: "starts soon" }
        : { kind: "you", next: "start it" };
    case "held":
      return { kind: "waits", next: item.heldFor.length > 0 ? `after ${nameOf(item.heldFor[0])}` : "held" };
    case "shelved":
      return { kind: "waits", next: "on the shelf" };
    case "waiting": {
      if (item.externalWaits.length > 0) return { kind: "waits", next: `after ${item.externalWaits[0].title}` };
      if (item.waitsOn.length > 0) return { kind: "waits", next: `after ${nameOf(item.waitsOn[0])}` };
      return { kind: "waits", next: "waits" };
    }
    default:
      return { kind: "none", next: "" };
  }
}

const count = (marks: readonly TaskMark[], test: (mark: TaskMark) => boolean) =>
  marks.reduce((n, mark) => (test(mark) ? n + 1 : n), 0);

/** PRL-FR-HFVU: the short state of a feature. The first state that needs somebody wins. */
export function featureWords(marks: readonly TaskMark[]): { words: string; tone: MarkKind } {
  if (marks.length === 0) return { words: "not planned", tone: "none" };
  const failed = count(marks, (m) => m.kind === "failed");
  if (failed > 0) return { words: failed === 1 ? "failed" : `${failed} failed`, tone: "failed" };
  const yours = marks.filter((m) => m.kind === "you");
  if (yours.length > 0) {
    if (yours.every((m) => m.next === "approve it")) return { words: `${yours.length} to approve`, tone: "you" };
    if (yours.every((m) => m.next === "answer it")) return { words: "asks you", tone: "you" };
    if (yours.length === 1) return { words: "1 waits for you", tone: "you" };
    return { words: `${yours.length} wait for you`, tone: "you" };
  }
  if (count(marks, (m) => m.kind === "agent") > 0) return { words: "runs", tone: "agent" };
  if (count(marks, (m) => m.kind !== "merged") === 0) return { words: "merged", tone: "merged" };
  if (count(marks, (m) => m.kind === "waits") > 0) return { words: "waits", tone: "waits" };
  return { words: "not started", tone: "none" };
}

/** PRL-FR-LNNO: whether a feature keeps its words where the names do not all fit. */
export const needsWords = (feature: LineFeature): boolean =>
  feature.tone === "you" || feature.tone === "agent" || feature.tone === "failed";

export interface ProjectLineInput {
  milestones: DeliveryMilestones | null;
  plan: FactoryPlan | null;
  state: FactoryState | null;
  index: HldIndex | null;
  gaps: HldGaps | null;
  coverage: readonly TaskCoverage[] | null;
  component: string | null;
  /** PRL-FR-NWRC: the names of the change requests with no task, by draft id. */
  requestNames?: ReadonlyMap<string, string>;
}

/** PRL-FR-NWRC: the change requests whose names the line needs. */
export const unnamedRequests = (state: FactoryState | null): string[] =>
  (state?.unpublished ?? []).filter((u) => u.itemId === null).map((u) => u.draftId);

/** PRL-FR-FZXI to PRL-FR-DSEZ: the whole line. */
export function projectLine(input: ProjectLineInput): ProjectLineModel {
  const { milestones, plan, state, index, gaps, coverage, component } = input;
  const components = featureComponents(index);
  const items = (state?.items ?? []).filter(
    (item) => item.status !== "dropped" && inComponent(item.hld, component, components),
  );
  const byId = new Map(items.map((item) => [item.itemId, item]));
  const position = new Map((state?.order ?? []).map((id, at) => [id, at]));
  const nameOf = (id: string) => plan?.byId.get(id)?.name ?? byId.get(id)?.name ?? id;
  const at = (id: string) => position.get(id) ?? Number.MAX_SAFE_INTEGER;
  const old = new Set((coverage ?? []).filter((c) => c.old).map((c) => c.featureId));
  const changed = new Set((gaps?.changedSincePlanned ?? []).flatMap((c) => c.itemIds));

  const leafMark = (item: FactoryItem): TaskMark => ({
    id: item.itemId,
    itemId: item.itemId,
    name: nameOf(item.itemId),
    ...markOf(item, nameOf),
  });

  const leavesUnder = new Map<string, FactoryItem[]>();
  const others = new Map<string, FactoryItem[]>();
  const push = (map: Map<string, FactoryItem[]>, key: string, item: FactoryItem) =>
    map.set(key, [...(map.get(key) ?? []), item]);
  const currentId = milestones?.milestones.find((m) => m.current)?.itemId ?? null;
  for (const item of items) {
    if (!LEAVES.has(item.kind)) continue;
    let parent = plan?.byId.get(item.itemId)?.parentId ?? null;
    while (parent && plan?.byId.get(parent)?.kind !== "feature") parent = plan?.byId.get(parent)?.parentId ?? null;
    if (parent) push(leavesUnder, parent, item);
    else if (!item.deliveredOutside) {
      // PRL-FR-SMRG: defects and ad-hoc items with no feature are the other work.
      const home = (plan ? milestoneOf(plan, item.itemId) : null) ?? currentId;
      if (home) push(others, home, item);
    }
  }

  const featureOfPlan = (item: FactoryItem): LineFeature => {
    const leaves = (leavesUnder.get(item.itemId) ?? []).slice().sort((a, b) => at(a.itemId) - at(b.itemId));
    const requests = (state?.unpublished ?? []).filter((u) => u.featureId === item.itemId && u.itemId === null);
    const outside = item.deliveredOutside;
    const marks: TaskMark[] = outside
      ? [{ id: item.itemId, itemId: item.itemId, name: nameOf(item.itemId), kind: "merged", next: "delivered outside the Factory" }]
      : [
          ...leaves.map(leafMark),
          ...requests.map(
            (u, n): TaskMark => ({
              id: u.draftId,
              itemId: null,
              name: input.requestNames?.get(u.draftId) ?? `Change request ${n + 1}`,
              kind: "you",
              next: "approve it",
            }),
          ),
        ];
    return {
      id: item.itemId,
      kind: "feature",
      name: nameOf(item.itemId),
      marks,
      merged: count(marks, (m) => m.kind === "merged"),
      ...featureWords(marks),
      outside,
      gap: changed.has(item.itemId) ? "changed" : null,
      coverageOld: old.has(item.itemId),
    };
  };

  const order = new Map((plan?.items ?? []).map((item, n) => [item.id, n]));
  const planned = items
    .filter((item) => item.kind === "feature")
    .sort((a, b) => (order.get(a.itemId) ?? 0) - (order.get(b.itemId) ?? 0));

  const lineMilestones: LineMilestone[] = (milestones?.milestones ?? []).map((m) => {
    const features = planned
      .filter((item) => plan && milestoneOf(plan, item.itemId) === m.itemId)
      .map(featureOfPlan);
    const other = (others.get(m.itemId) ?? []).map(leafMark);
    if (other.length > 0) {
      features.push({
        id: `other:${m.itemId}`,
        kind: "other",
        name: "Other work",
        marks: other,
        merged: count(other, (mark) => mark.kind === "merged"),
        ...featureWords(other),
        outside: false,
        gap: null,
        coverageOld: false,
      });
    }
    const all = features.flatMap((f) => f.marks);
    return {
      id: m.itemId,
      name: m.name,
      due: m.due,
      release: m.release ?? null,
      current: m.current,
      merged: count(all, (mark) => mark.kind === "merged"),
      total: all.length,
      features,
    };
  });

  const files = (index?.files ?? []).filter((f) => !f.missing && (component === null || f.component === component));
  const hldFeatures = files.flatMap((f) => f.features);
  const unplannedIds = new Set(gaps?.unplanned ?? []);
  const unplanned = hldFeatures.filter((f) => unplannedIds.has(f.id));
  const hasPlan = lineMilestones.length > 0;
  // PRL-FR-VMGU: with no plan, each feature of the HLD stands after HLD (PRL-FR-DSEZ).
  const loose = (hasPlan ? unplanned : hldFeatures).map(
    (f): LineFeature => ({
      id: f.id,
      kind: "hld_feature",
      name: f.title,
      marks: [],
      merged: 0,
      words: "not planned",
      tone: "none",
      outside: false,
      gap: "unplanned",
      coverageOld: false,
    }),
  );

  const currentAt = lineMilestones.findIndex((m) => m.current);
  const cut = currentAt < 0 ? 0 : currentAt;
  return {
    empty: files.length === 0 && !hasPlan,
    hld: {
      files: files.map((f) => f.path),
      features: hldFeatures.length,
      unplanned: unplanned.length,
      changed: (gaps?.changedSincePlanned ?? []).filter(
        (c) => component === null || components.get(c.featureId) === component,
      ).length,
    },
    done: lineMilestones.slice(0, cut),
    milestones: lineMilestones.slice(cut),
    loose,
  };
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** `31 Mar`, and with `year` `31 Mar 2027`. The text itself where it is no date. */
export function dueWords(due: string, year = false): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(due);
  if (!match) return due;
  const month = MONTHS[Number(match[2]) - 1];
  return month ? `${Number(match[3])} ${month}${year ? ` ${match[1]}` : ""}` : due;
}

/** PRL-FR-VMGU: the gap line of the details of **HLD**, or null with no gap. */
export function gapWords(hld: ProjectLineModel["hld"]): string | null {
  const parts = [
    hld.unplanned > 0 ? `${hld.unplanned} not planned yet` : null,
    hld.changed > 0 ? `${hld.changed} changed after the plan` : null,
  ].filter(Boolean);
  return parts.length > 0 ? parts.join(", ") : null;
}
