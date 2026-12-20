/**
 * The pure parts of the decision inbox (`INB-decision-inbox.md`): the groups,
 * the badges, the actions, and the route of each kind.
 */
import type { FactoryRoute } from "../../state/factoryRoutes";
import type { HldIndex, InboxGroup, InboxItem, InboxKind } from "../../types";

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
};

/** INB-FR-XWKE: a group shows this many rows before `N more`. */
export const GROUP_CUT = 5;

/** The HLD file an HLD hunk item is about: the file whose path ends with its title. */
function hldFileFor(item: InboxItem, index: HldIndex | null): string | null {
  const files = (index?.files ?? []).filter((f) => !f.missing);
  const named = files.find((f) => f.path === item.title || f.path.endsWith(`/${item.title}`));
  return named?.path ?? files[0]?.path ?? null;
}

/** INB-FR-MMGR / INB-FR-LFYP: the surface that a row opens. */
export function inboxRoute(item: InboxItem, index: HldIndex | null): FactoryRoute | null {
  switch (item.kind) {
    case "run_question":
      return { kind: "run", runId: item.runId, view: "question" };
    case "failed_run":
      return { kind: "run", runId: item.runId, view: "failure" };
    case "cost_gate":
      return { kind: "run", runId: item.runId, view: "cost_gate" };
    case "feature":
      return { kind: "roadmap_proposal", itemId: item.itemId };
    case "change_request":
      // CRA-FR-TSGD: the first change request of the row is selected in the tab of its feature.
      return { kind: "change_request", itemId: item.itemIds[0] ?? item.itemId ?? null };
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
  }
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
