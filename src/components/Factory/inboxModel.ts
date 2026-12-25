/**
 * The pure parts of the decision inbox (`INB-decision-inbox.md`): the groups,
 * the badges, the actions, and the route of each kind.
 */
import type { FactoryRoute } from "../../state/factoryRoutes";
import { minutesLeft, minutesLeftWords } from "../../state/graduation/liveEscalation";
import { followUpEntryId } from "../../state/graduation/runEntries";
import type { HldIndex, InboxGroup, InboxItem, InboxKind, InboxRecommendation, MergeState } from "../../types";
import { mergeReasonWords } from "./tabs/mgdModel";

/** INB-FR-OGRH: the group headings, in order. */
export const GROUPS: readonly { group: InboxGroup; label: string }[] = [
  { group: "blocks_work", label: "Blocks work" },
  { group: "approvals", label: "Approvals" },
  { group: "merges", label: "Merges" },
];

type Tone = "danger" | "warn" | "accent" | null;

/** INB-FR-LRMQ / INB-FR-AFJU: the badge word, its tone, and the action of each kind. */
export const KIND_LOOK: Readonly<Record<InboxKind, { badge: string; tone: Tone; action: string }>> = {
  run_question: { badge: "question", tone: "danger", action: "Answer" },
  failed_run: { badge: "failed", tone: "danger", action: "Open" },
  cost_gate: { badge: "cost limit", tone: "warn", action: "Open" },
  go: { badge: "go", tone: "accent", action: "Review and go" },
  hld_hunk: { badge: "HLD hunks", tone: null, action: "Review" },
  queue_proposal: { badge: "queue", tone: null, action: "Review" },
  focus_proposal: { badge: "focus", tone: null, action: "Review" },
  follow_up: { badge: "follow-up", tone: null, action: "Review" },
  merge: { badge: "merge", tone: "accent", action: "Review" },
};

/** INB-FR-AFJU: the action of a row. The rows of a plan proposal that are in no package have no Go. */
export const actionOf = (item: InboxItem): string =>
  item.kind === "go" && !item.go ? "Review" : KIND_LOOK[item.kind].action;

/** INB-FR-XWKE: a group shows this many rows before `N more`. */
export const GROUP_CUT = 5;

/** The HLD file an HLD hunk item is about: the file whose path ends with its title. */
function hldFileFor(item: InboxItem, index: HldIndex | null): string | null {
  const files = (index?.files ?? []).filter((f) => !f.missing);
  const named = files.find((f) => f.path === item.title || f.path.endsWith(`/${item.title}`));
  // DIB-FR-FSBB: the title is the path. The brief has no index at hand.
  return named?.path ?? files[0]?.path ?? (index === null ? item.title || null : null);
}

/** INB-FR-MMGR / INB-FR-LFYP / INB-FR-XMNU: the surface that a row opens. */
export function inboxRoute(item: InboxItem, index: HldIndex | null): FactoryRoute | null {
  switch (item.kind) {
    case "run_question":
      return { kind: "run", runId: item.runId, view: "question" };
    case "failed_run":
      return { kind: "run", runId: item.runId, view: "failure" };
    case "cost_gate":
      return { kind: "run", runId: item.runId, view: "cost_gate" };
    case "go":
      // The rows of a plan proposal that are in no package have no Go.
      return item.go
        ? { kind: "go", scope: item.go.scope, name: item.title }
        : { kind: "roadmap_proposal", itemId: null };
    case "merge":
      return { kind: "merge", itemId: item.itemId, runId: item.runId };
    case "hld_hunk": {
      const path = hldFileFor(item, index);
      return path ? { kind: "hld_file", path } : null;
    }
    case "queue_proposal":
    case "focus_proposal":
      // INB-FR-LFYP: the card of the proposal in the Factory Floor.
      return { kind: "queue_proposal", proposalId: item.proposalRef?.id ?? null };
    case "follow_up": {
      // INB-FR-XMNU: the run tab of the run, with the entry in view.
      const ref = item.proposalRef;
      return ref?.kind === "follow_up"
        ? { kind: "run", runId: item.runId, view: "run", entry: followUpEntryId(ref.id) }
        : { kind: "run", runId: item.runId, view: "run" };
    }
  }
}

/** INB-FR-OYWQ: why the merge needs the author: `green, ready to merge`, or its first reason with `+N`. */
function mergeNeed(merge: MergeState): string | null {
  if (merge.state === "green") return "green, ready to merge";
  const [first, ...others] = merge.reasons.map(mergeReasonWords);
  if (!first) return null;
  return others.length > 0 ? `${first} +${others.length}` : first;
}

/** INB-FR-OYWQ: `PR open`, `PR closed`, or `no PR`. Null where the answer carries no field. */
function pullRequestWords(item: InboxItem): string | null {
  switch (item.pullRequestState) {
    case "open":
      return "PR open";
    case "closed":
      return "PR closed";
    case null:
      return "no PR";
    case undefined:
      return null;
  }
}

/**
 * DIB-FR-OVFP: the review verdict, the count of reviews, and the proof of a
 * merge row, in words. Empty for another kind, and for a field the answer
 * does not carry.
 */
export function mergeFacts(item: InboxItem): string[] {
  if (item.kind !== "merge") return [];
  const count = item.reviewCount ?? null;
  return [
    item.merge ? mergeNeed(item.merge) : null,
    item.reviewVerdict ? `review ${item.reviewVerdict}` : null,
    count !== null && count > 0 ? `${count} ${count === 1 ? "review" : "reviews"}` : null,
    item.proofAttached === true ? "proof attached" : item.proofAttached === false ? "no proof" : null,
    pullRequestWords(item),
  ].filter((part): part is string => part !== null);
}

/**
 * INB-FR-FBQS / DIB-FR-VRDP: `agent waits · N min left` on a run question whose
 * agent waits, with the whole minutes left at `nowMs`. `null` for another row,
 * and after the wait ended.
 */
export function agentWaitsFact(item: InboxItem, nowMs: number): string | null {
  if (item.kind !== "run_question") return null;
  const minutes = minutesLeft(item.liveUntil, nowMs);
  return minutes !== null && minutes > 0 ? `agent waits · ${minutesLeftWords(minutes)}` : null;
}

/** INB-FR-PJWW: what a go row waits for, in counts that are not zero. */
export function goFacts(item: InboxItem): string[] {
  const go = item.go;
  if (!go) return [];
  // The feature itself is approved with its work, so it is not counted.
  const requests = go.approves.filter((id) => go.scope.kind !== "feature" || id !== go.scope.itemId).length;
  return [
    go.scope.kind === "package" ? "new feature" : null,
    requests > 0 ? `${requests} ${requests === 1 ? "change request" : "change requests"} to approve` : null,
    go.withoutTask > 0 ? `${go.withoutTask} with no task yet` : null,
    go.starts.length > 0 ? `${go.starts.length} can start` : null,
  ].filter((part): part is string => part !== null);
}

/** INB-FR-YOZS: the recommended answer in words. */
export const recommendedWords = ({ answer, reason }: InboxRecommendation): string => `Recommended: ${answer} · ${reason}`;

/** INB-FR-FGTX: a row that carries a recommendation. */
export type RecommendedItem = InboxItem & { recommendation: InboxRecommendation };

/** INB-FR-FGTX: the rows that carry a recommendation, in the order of the answer. */
export const recommended = (items: readonly InboxItem[]): RecommendedItem[] =>
  items.filter((item): item is RecommendedItem => item.recommendation !== undefined);

/** One group of the inbox with its rows, in the order of the answer. */
export interface InboxSection {
  group: InboxGroup;
  label: string;
  items: InboxItem[];
}

/** INB-FR-OGRH: the groups that hold an item, in group order. The UI sorts nothing inside a group. */
export function sections(items: InboxItem[]): InboxSection[] {
  return GROUPS.map(({ group, label }) => ({
    group,
    label,
    items: items.filter((item) => item.group === group),
  })).filter((s) => s.items.length > 0);
}

/**
 * INB-FR-KSJG: the row to select after a refresh. A row that is still in the
 * new list stays selected. Otherwise the row at the same position is selected.
 */
export function keepSelection(
  previous: InboxItem[],
  selected: string | null,
  next: InboxItem[],
): string | null {
  if (selected === null || next.length === 0) return null;
  if (next.some((item) => item.id === selected)) return selected;
  const at = previous.findIndex((item) => item.id === selected);
  if (at < 0) return null;
  return next[Math.min(at, next.length - 1)].id;
}

/**
 * INB-FR-XWKE / INB-FR-KSJG: the group that must show all its rows so that
 * `selected` is on screen, or null where the row shows already.
 */
export function groupToOpen(
  groups: InboxSection[],
  expanded: ReadonlySet<string>,
  selected: string | null,
): InboxGroup | null {
  if (selected === null) return null;
  for (const g of groups) {
    const at = g.items.findIndex((item) => item.id === selected);
    if (at < 0) continue;
    return at >= GROUP_CUT && !expanded.has(g.group) ? g.group : null;
  }
  return null;
}
