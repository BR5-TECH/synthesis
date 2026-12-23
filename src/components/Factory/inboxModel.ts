/**
 * The pure parts of the decision inbox (`INB-decision-inbox.md`): the groups,
 * the badges, the actions, and the route of each kind.
 */
import type { FactoryRoute } from "../../state/factoryRoutes";
import { minutesLeft, minutesLeftWords } from "../../state/graduation/liveEscalation";
import type { HldIndex, InboxGroup, InboxItem, InboxKind } from "../../types";
import { followUpEntryId, noteEntryId } from "../../state/graduation/runEntries";

/** INB-FR-OGRH: the group headings, in order. */
export const GROUPS: readonly { group: InboxGroup; label: string }[] = [
  { group: "blocks_work", label: "Blocks work" },
  { group: "approvals", label: "Approvals" },
  { group: "merges", label: "Merges" },
  { group: "reminders", label: "Reminders" },
];

type Tone = "danger" | "warn" | "accent" | null;

/** INB-FR-LRMQ / INB-FR-AFJU: the badge word, its tone, and the action of each kind. */
export const KIND_LOOK: Readonly<Record<InboxKind, { badge: string; tone: Tone; action: string }>> = {
  run_question: { badge: "question", tone: "danger", action: "Answer" },
  failed_run: { badge: "failed", tone: "danger", action: "Open" },
  cost_gate: { badge: "cost limit", tone: "warn", action: "Open" },
  feature: { badge: "features", tone: null, action: "Review" },
  change_request: { badge: "change requests", tone: null, action: "Review" },
  batch_start: { badge: "batch", tone: null, action: "Decide" },
  merge: { badge: "merge", tone: "accent", action: "Review" },
  hld_hunk: { badge: "HLD hunks", tone: null, action: "Review" },
  queue_proposal: { badge: "queue", tone: null, action: "Review" },
  hld_gaps: { badge: "HLD gaps", tone: null, action: "Review" },
  change_set: { badge: "no task yet", tone: null, action: "Review" },
  follow_up: { badge: "follow-up", tone: null, action: "Review" },
  agent_note: { badge: "note", tone: "warn", action: "Open" },
};

/** INB-FR-XWKE: a group shows this many rows before `N more`. */
export const GROUP_CUT = 5;

/** The HLD file an HLD hunk item is about: the file whose path ends with its title. */
function hldFileFor(item: InboxItem, index: HldIndex | null): string | null {
  const files = (index?.files ?? []).filter((f) => !f.missing);
  const named = files.find((f) => f.path === item.title || f.path.endsWith(`/${item.title}`));
  return named?.path ?? files[0]?.path ?? null;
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
    case "feature":
      // RMP-FR-VHAE: the features of a milestone that are in the plan open in
      // the full feature view. A plan proposal opens the roadmap proposal tab.
      return item.proposalRef === null && item.itemIds.length > 0
        ? { kind: "plan_feature", itemId: item.itemIds[0] }
        : { kind: "roadmap_proposal", itemId: item.itemId };
    case "change_request":
      // CRA-FR-TSGD: the first change request of the row is selected in the tab of its feature.
      return { kind: "change_request", itemId: item.itemIds[0] ?? item.itemId ?? null };
    case "change_set":
      // INB-FR-PJWW: the change request tab of the feature.
      return { kind: "change_request", itemId: item.itemId };
    case "batch_start":
      return { kind: "batch_decision", itemId: item.itemId, itemIds: item.itemIds };
    case "merge":
      return { kind: "merge", itemId: item.itemId, runId: item.runId };
    case "hld_hunk": {
      const path = hldFileFor(item, index);
      return path ? { kind: "hld_file", path } : null;
    }
    case "hld_gaps": {
      const path = index?.files.find((f) => !f.missing)?.path ?? null;
      return path ? { kind: "hld_file", path, gapFilter: true } : null;
    }
    case "queue_proposal":
      return { kind: "queue_proposal", proposalId: item.proposalRef?.id ?? null };
    case "follow_up":
    case "agent_note": {
      // INB-FR-XMNU: the run tab of the run, with the entry in view.
      const ref = item.proposalRef;
      const entry =
        item.kind === "follow_up" && ref?.kind === "follow_up"
          ? followUpEntryId(ref.id)
          : item.kind === "agent_note" && ref?.kind === "note"
            ? noteEntryId(ref.id)
            : null;
      return entry
        ? { kind: "run", runId: item.runId, view: "run", entry }
        : { kind: "run", runId: item.runId, view: "run" };
    }
  }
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

/** INB-FR-PJWW: the title of a row. A waiting change set names its feature and the count of its change requests. */
export function rowTitle(item: InboxItem): string {
  if (item.kind !== "change_set") return item.title;
  const n = item.waitingCount;
  return `${item.title}: ${n} ${n === 1 ? "change request has" : "change requests have"} no task yet`;
}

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
