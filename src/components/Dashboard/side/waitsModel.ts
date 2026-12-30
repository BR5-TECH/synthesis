/**
 * The pure parts of the decision inbox (`INB-decision-inbox.md`): the groups,
 * the badges, and the actions.
 */
import { minutesLeft, minutesLeftWords } from "../../../state/graduation/liveEscalation";
import type { HldIndex, InboxGroup, InboxItem, InboxKind, InboxRecommendation, MergeState, PackageKind } from "../../../types";
import { mergeReasonWords } from "../../Factory/tabs/mgdModel";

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
  failed_run: { badge: "failed", tone: "danger", action: "Decide" },
  cost_gate: { badge: "cost limit", tone: "warn", action: "Decide" },
  request_question: { badge: "request", tone: "accent", action: "Answer" },
  go: { badge: "go", tone: "accent", action: "Review and go" },
  hld_hunk: { badge: "edits", tone: null, action: "Review" },
  queue_proposal: { badge: "queue", tone: null, action: "Review" },
  focus_proposal: { badge: "goal", tone: null, action: "Review" },
  follow_up: { badge: "follow-up", tone: null, action: "Review" },
  conflict: { badge: "conflict", tone: "warn", action: "Decide now" },
  drift: { badge: "drift", tone: null, action: "Review" },
  merge: { badge: "merge", tone: "accent", action: "Review" },
};

/** INB-FR-AFJU: the action of a row. The rows of a plan proposal that are in no package have no Go. */
export const actionOf = (item: InboxItem): string =>
  item.kind === "go" && !item.go ? "Review" : KIND_LOOK[item.kind].action;

/** INB-FR-XWKE: a group shows this many rows before `N more`. */
export const GROUP_CUT = 5;

/** DIB-FR-FSBB: the HLD file that an item of the kind `hld_hunk` is about. Its title is the path. */
export function hldFileOf(item: InboxItem, index: HldIndex | null): string | null {
  const files = (index?.files ?? []).filter((f) => !f.missing);
  const named = files.find((f) => f.path === item.title || f.path.endsWith(`/${item.title}`));
  return named?.path ?? files[0]?.path ?? (index === null ? item.title || null : null);
}

/** INB-FR-LFYP: an item with no card of its own: the rows of a plan proposal that are in no package. */
export const hasNoCard = (item: InboxItem): boolean => item.kind === "go" && !item.go;

/** INB-FR-HOTX: the title of the row of the conflicts. */
export function conflictTitle(item: InboxItem): string {
  const open = item.conflict?.open ?? 0;
  const count = open === 1 ? "1 conflict" : `${open} conflicts`;
  return item.title !== "" && !item.title.includes(",") ? `${count} with ${item.title}` : count;
}

/** INB-FR-HOTX: how many answers of the agent the row has. */
export function conflictFacts(item: InboxItem): string[] {
  const suggested = item.conflict?.suggested ?? 0;
  return suggested === 0 ? [] : [suggested === 1 ? "1 answer of the agent" : `${suggested} answers of the agent`];
}

/** INB-FR-VRUM: what a drift check asks, in counts that are not zero. A missing test is missing work. */
export function driftFacts({ drift }: InboxItem): string[] {
  if (!drift) return [];
  const counts: [number, string][] = [
    [drift.oldText, "old text"],
    [drift.missingWork + drift.missingTest, "missing work"],
    [drift.yourCall, "your call"],
    [drift.small, "small"],
    [drift.toPlan, "to plan"],
  ];
  return counts.filter(([n]) => n > 0).map(([n, words]) => `${n} ${words}`);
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

/** INB-FR-PJWW, BTD-FR-UKLN: what a package makes, or the ticket that it takes. An older backend knows the feature alone. */
export const newWorkWords = ({ makes, ticket }: { makes?: PackageKind | null; ticket?: number | null }): string =>
  ticket ? `ticket #${ticket}` : makes === "defect" ? "new defect" : "new feature";

/** FOR-FR-DITV, FOR-FR-GNRE: the package is one plan item with one task as its text. */
export const isSingle = (makes: PackageKind | null | undefined): boolean => makes === "defect" || makes === "task";

/** INB-FR-YBGZ: who sent the request, and how many questions wait. */
export function requestFacts(item: InboxItem): string[] {
  if (!item.request) return [];
  const { questions } = item.request;
  return [item.from ? `From ${item.from}` : null, `${questions} ${questions === 1 ? "question" : "questions"}`].filter(
    (part): part is string => part !== null,
  );
}

/** INB-FR-PJWW: what a go row waits for, in counts that are not zero. */
export function goFacts(item: InboxItem): string[] {
  const go = item.go;
  if (!go) return [];
  // The feature itself is approved with its work, so it is not counted.
  const requests = go.approves.filter((id) => go.scope.kind !== "feature" || id !== go.scope.itemId).length;
  return [
    go.scope.kind === "package" ? newWorkWords(go) : null,
    item.from ? `From ${item.from}` : null,
    requests > 0 ? `${requests} ${requests === 1 ? "task" : "tasks"} to approve` : null,
    go.withoutTask > 0 ? `${go.withoutTask} not in the plan` : null,
    go.starts.length > 0 ? `${go.starts.length} can start` : null,
  ].filter((part): part is string => part !== null);
}

/** INB-FR-LYFU: what a rejection of the item does. */
export function rejectWords(item: InboxItem): string {
  const { archives = 0, shelves = 0 } = item.reject ?? {};
  const tasks = (n: number) => `${n} ${n === 1 ? "task" : "tasks"}`;
  if (archives + shelves > 0) {
    const done = [archives > 0 ? `archives ${tasks(archives)}` : null, shelves > 0 ? `puts ${tasks(shelves)} on the shelf` : null];
    return `This ${done.filter(Boolean).join(" and ")}. You can bring ${archives + shelves === 1 ? "it" : "them"} back.`;
  }
  switch (item.kind) {
    case "hld_hunk":
      return "This rejects the edits. The document stays as it is.";
    case "queue_proposal":
      return "The order of the work stays as it is.";
    case "focus_proposal":
      return "The goal stays as it is.";
    case "follow_up":
      return "This dismisses the follow-up. No task is made.";
    default:
      return "This rejects the proposed work. Nothing of it goes into the plan.";
  }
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
