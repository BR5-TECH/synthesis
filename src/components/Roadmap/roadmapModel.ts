/**
 * The pure model of the roadmap proposal tab (`RMP-roadmap-proposal.md`): the
 * feature cards of the open proposals, their decision states, the groups by
 * release and milestone, the tab label, and the coverage.
 *
 * A feature card is a `create_issue` or `modify_issue` row of a plan proposal
 * (`MPR-map-plan-proposals.md`). Its milestone is the milestone field of the
 * row, as the edits of the tab leave it, or the `create_milestone` row that it
 * names.
 */
import type { FactoryPlan } from "../../state/factoryPlan";
import { milestoneOf } from "../../state/factoryPlan";
import { rowTitle } from "../../state/mapPlan/derive";
import type { DeliverySource, FactoryState, HldGaps, HldIndex, MapPlanProposal, MapPlanRow, OrderRef } from "../../types";
import { parseFeatureBody, type FeatureDoc } from "./featureBody";

/** RMP-FR-YETW: the decision state of a card. */
export type CardState = "to decide" | "accepted" | "rejected" | "failed";

/** RMP-FR-YETW: the tone of each decision state, as a `badge` modifier. */
export const STATE_TONE: Readonly<Record<CardState, "warn" | "ok" | "danger">> = {
  "to decide": "warn",
  accepted: "ok",
  rejected: "danger",
  failed: "danger",
};

/** RMP-FR-YETW: the decision state from the row status of MPV-FR-JXFA. */
export function cardState(row: MapPlanRow): CardState {
  switch (row.state) {
    case "waiting":
      return "to decide";
    case "accepted":
      return "accepted";
    case "rejected":
      return "rejected";
    case "failed":
      return "failed";
  }
}

/** The milestone of a card: a milestone of the plan, a milestone row of the proposal, or none. */
export type CardMilestone =
  | { kind: "plan"; itemId: string; title: string }
  | { kind: "row"; key: string; title: string; release: string | null }
  | { kind: "none" };

/** RMP-FR-BTBA: one feature card. */
export interface FeatureCard {
  /** The proposal id and the row key, which identify the card. */
  id: string;
  discussionId: string;
  proposalId: string;
  row: MapPlanRow;
  /** The ID shown on the card: the plan item of an accepted row, else the row key. */
  label: string;
  name: string;
  cites: string[];
  milestone: CardMilestone;
  doc: FeatureDoc;
  state: CardState;
  /** The plan item of an accepted row, or null. */
  itemId: string | null;
  /** RMP-FR-KLYF: the change requests of the package, in their order. */
  changes: PackageChange[];
}

/** RMP-FR-KLYF: one change request of a package. */
export interface PackageChange {
  key: string;
  name: string;
  /** The prompt of the change, as Markdown. */
  body: string;
  /** What must merge first, in words, or null. */
  after: string | null;
}

/**
 * MPR-FR-SDHR, RMP-FR-KLYF: the change requests that name `featureKey` as
 * their feature. Each one stands after the ones of the package that it waits
 * for. A rejected one is no part of the package.
 */
export function packageChanges(proposal: MapPlanProposal, featureKey: string): PackageChange[] {
  const rows = proposal.rows.filter(
    (row): row is Extract<MapPlanRow, { kind: "new_draft" }> =>
      row.kind === "new_draft" && row.fields.parentRow === featureKey && row.state !== "rejected",
  );
  const refs = (row: (typeof rows)[number]) => row.fields.after ?? [];
  const placed = new Set<string>();
  const ordered: typeof rows = [];
  while (ordered.length < rows.length) {
    const left = rows.filter((r) => !placed.has(r.key));
    // A loop of the order has no first row, so its rows keep the proposal order.
    const next = left.find((r) => refs(r).every((ref) => !("row" in ref) || !left.some((l) => l.key === ref.row))) ?? left[0];
    placed.add(next.key);
    ordered.push(next);
  }
  const nameOf = (ref: OrderRef): string | null => {
    if (!("row" in ref)) return ref.name;
    const named = proposal.rows.find((r) => r.key === ref.row);
    return named ? rowTitle(named) : null;
  };
  return ordered.map((row) => ({
    key: row.key,
    name: row.fields.name,
    body: row.fields.body,
    after:
      refs(row)
        .map(nameOf)
        .filter((name) => name !== null)
        .join(", ") || null,
  }));
}

type SourceKind = "github" | "file";

/** The source of a proposal (MPR-FR-MNTY). An absent value reads as GitHub. */
export function sourceOf(proposal: MapPlanProposal): SourceKind {
  return (proposal as { source?: string }).source === "file" ? "file" : "github";
}

/**
 * The plan item id of an issue or milestone number. A `file` source names Flow
 * item ids (MPR-FR-MNTY), and a GitHub plan names `issue-N` and `milestone-N`.
 */
export function planItemId(value: number | string, kind: "issue" | "milestone", source: SourceKind): string {
  if (typeof value === "string" || source === "file") return String(value);
  return `${kind}-${value}`;
}

/** RMP-FR-AZRJ: the plan item that an accepted row made or changed, or null. */
export function acceptedItemId(row: MapPlanRow, source: SourceKind): string | null {
  if (row.state !== "accepted") return null;
  if (row.kind === "modify_issue") return planItemId(row.fields.number, "issue", source);
  if (row.kind === "create_issue" && row.result?.issueNumber !== undefined) {
    return planItemId(row.result.issueNumber, "issue", source);
  }
  return null;
}

function milestoneOfRow(row: MapPlanRow, proposal: MapPlanProposal, source: SourceKind): CardMilestone {
  if (row.kind === "create_issue") {
    if (row.fields.milestone) {
      return {
        kind: "plan",
        itemId: planItemId(row.fields.milestone.number, "milestone", source),
        title: row.fields.milestone.title,
      };
    }
    if (row.fields.milestoneRow) {
      const target = proposal.rows.find((r) => r.key === row.fields.milestoneRow);
      if (target?.kind === "create_milestone") {
        return { kind: "row", key: target.key, title: target.fields.title, release: target.fields.release ?? null };
      }
    }
    return { kind: "none" };
  }
  if (row.kind === "modify_issue") {
    const change = row.fields.changes.find((c) => c.field === "milestone");
    const after = change?.after as { number?: number | string; title?: string } | null | undefined;
    if (after && after.number !== undefined) {
      return { kind: "plan", itemId: planItemId(after.number, "milestone", source), title: after.title ?? String(after.number) };
    }
  }
  return { kind: "none" };
}

/** RMP-FR-BTBA: the cards of the proposals, in proposal order and row order. */
export function featureCards(proposals: readonly MapPlanProposal[]): FeatureCard[] {
  const out: FeatureCard[] = [];
  for (const proposal of proposals) {
    const source = sourceOf(proposal);
    for (const row of proposal.rows) {
      if (row.kind !== "create_issue" && row.kind !== "modify_issue") continue;
      const body =
        row.kind === "create_issue"
          ? (row.fields.body ?? "")
          : String(row.fields.changes.find((c) => c.field === "body")?.after ?? "");
      const itemId = acceptedItemId(row, source);
      out.push({
        id: `${proposal.id}:${row.key}`,
        discussionId: proposal.discussionId,
        proposalId: proposal.id,
        row,
        label: itemId ?? row.key,
        name: row.fields.title,
        cites: row.kind === "create_issue" ? (row.fields.hld ?? []) : [],
        milestone: milestoneOfRow(row, proposal, source),
        doc: parseFeatureBody(body),
        state: cardState(row),
        itemId,
        changes: row.kind === "create_issue" ? packageChanges(proposal, row.key) : [],
      });
    }
  }
  return out;
}

/** One milestone of the body. */
export interface MilestoneGroup {
  key: string;
  title: string;
  /** Collapsed context: a milestone of the plan that no card names. */
  context: boolean;
  /** The delivery state of a plan milestone, or `proposed` for a new one. */
  state: string;
  /** The features that the plan holds in the milestone. */
  planFeatures: number;
  cards: FeatureCard[];
}

/** One release of the body, or the milestones that name no release. */
export interface ReleaseGroup {
  release: string | null;
  milestones: MilestoneGroup[];
}

const milestoneKey = (m: CardMilestone) =>
  m.kind === "plan" ? `plan:${m.itemId}` : m.kind === "row" ? `row:${m.key}` : "none";

/**
 * RMP-FR-JABO: the cards by release, then by milestone, in plan order. A
 * milestone of the plan that no card names shows collapsed, as context. New
 * milestones follow the plan, and the cards with no milestone come last.
 */
export function groupCards(
  cards: readonly FeatureCard[],
  plan: FactoryPlan | null,
  states: ReadonlyMap<string, string>,
): ReleaseGroup[] {
  const byKey = new Map<string, FeatureCard[]>();
  for (const card of cards) {
    const key = milestoneKey(card.milestone);
    byKey.set(key, [...(byKey.get(key) ?? []), card]);
  }
  const groups: { release: string | null; group: MilestoneGroup }[] = [];
  const featureCount = (milestoneId: string) =>
    plan?.items.filter((i) => i.kind === "feature" && milestoneOf(plan, i.id) === milestoneId).length ?? 0;
  for (const item of plan?.items ?? []) {
    if (item.kind !== "milestone") continue;
    const key = `plan:${item.id}`;
    const named = byKey.get(key) ?? [];
    byKey.delete(key);
    groups.push({
      release: item.release,
      group: {
        key,
        title: item.name,
        context: named.length === 0,
        state: states.get(item.id) ?? "",
        planFeatures: featureCount(item.id),
        cards: named,
      },
    });
  }
  for (const [key, named] of byKey) {
    if (key === "none") continue;
    const m = named[0].milestone;
    groups.push({
      release: m.kind === "row" ? m.release : null,
      group: { key, title: m.kind === "none" ? "" : m.title, context: false, state: "proposed", planFeatures: 0, cards: named },
    });
  }
  const none = byKey.get("none");
  if (none) {
    groups.push({
      release: null,
      group: { key: "none", title: "No milestone", context: false, state: "", planFeatures: 0, cards: none },
    });
  }
  const releases: ReleaseGroup[] = [];
  for (const { release, group } of groups) {
    const last = releases[releases.length - 1];
    if (last && last.release === release) last.milestones.push(group);
    else releases.push({ release, milestones: [group] });
  }
  return releases;
}

/** RMP-FR-KSLV: the tab label, with the one milestone that every pending card names. */
export function roadmapLabel(cards: readonly FeatureCard[]): string {
  const pending = cards.filter((c) => c.state === "to decide");
  if (pending.length === 0) return "Roadmap proposal";
  const titles = new Set(pending.map((c) => (c.milestone.kind === "none" ? null : c.milestone.title)));
  const [only] = [...titles];
  return titles.size === 1 && only ? `Roadmap proposal · ${only}` : "Roadmap proposal";
}

/** RMP-FR-ZKNO: `N of M HLD features planned or specified`. */
export function coverageLine(index: HldIndex | null, gaps: HldGaps | null): string | null {
  if (!index || !gaps) return null;
  const total = index.files.reduce((n, f) => n + f.features.length, 0);
  if (total === 0) return null;
  return `${total - gaps.unplanned.length} of ${total} HLD features planned or specified`;
}

/** RMP-FR-ZKNO: `N of M decided`. */
export function decidedLine(cards: readonly FeatureCard[]): string {
  return `${cards.filter((c) => c.state !== "to decide").length} of ${cards.length} decided`;
}

/** RMP-FR-WVPE: one unplanned HLD feature with the cards that cite it. */
export interface CoverageRow {
  featureId: string;
  title: string;
  cards: FeatureCard[];
}

/** RMP-FR-WVPE: the HLD features with no plan item, each with the cards that cite it. */
export function coverageRows(index: HldIndex | null, gaps: HldGaps | null, cards: readonly FeatureCard[]): CoverageRow[] {
  if (!gaps) return [];
  const titles = new Map<string, string>();
  for (const file of index?.files ?? []) for (const f of file.features) titles.set(f.id, f.title);
  return gaps.unplanned.map((featureId) => ({
    featureId,
    title: titles.get(featureId) ?? "",
    cards: cards.filter((c) => c.cites.includes(featureId) && c.state !== "rejected"),
  }));
}

/** RMP-FR-VIBD / RMP-FR-VTJF: the approval of the plan item of an accepted card. */
export function approvalOf(state: FactoryState | null, itemId: string | null): "approved" | "not_approved" | "unknown" {
  if (!state || !itemId) return "unknown";
  const item = state.items.find((i) => i.itemId === itemId);
  if (!item) return "unknown";
  return item.approval === "approved" ? "approved" : "not_approved";
}

/** RMP-FR-ISEC: the issue URL that the delivery source and the issue number give, or null. */
export function issueUrl(itemId: string, source: DeliverySource | null): string | null {
  const number = /^issue-(\d+)$/.exec(itemId)?.[1];
  if (!number || source?.kind !== "github") return null;
  const { host, owner, name } = source.repository;
  return `https://${host || "github.com"}/${owner}/${name}/issues/${number}`;
}
