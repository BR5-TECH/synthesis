/**
 * A package of a plan proposal (`MPR-map-plan-proposals.md` MPR-FR-SDHR): one
 * new feature with the tasks that name it, or one new defect with its
 * task. The surfaces give a Go on
 * it with the draft edits of the author (`MPV-map-proposal-review.md`
 * MPV-FR-DSCA, `RMP-roadmap-proposal.md` RMP-FR-DTPP).
 */
import * as api from "../../api";
import { logWarn } from "../../logging";
import type { GoScope, MapPlanProposal, MapPlanRow, RowEdits } from "../../types";
import { openGo } from "../batchDecision";
import { factoryErrorCode } from "../factoryErrors";
import { showFactoryRefusal } from "../factoryToasts";
import { rowTitle } from "./derive";
import { acceptEdits } from "./edits";
import type { MapPlanReviewStore } from "./reviewStore";

type TaskRow = Extract<MapPlanRow, { kind: "new_draft" }>;

const changesOf = (proposal: MapPlanProposal, featureKey: string): TaskRow[] =>
  proposal.rows.filter((r): r is TaskRow => r.kind === "new_draft" && r.fields.parentRow === featureKey);

/** The keys of the rows of the same proposal that a task waits for. */
export const rowsBefore = (row: MapPlanRow): string[] =>
  row.kind === "new_draft" ? (row.fields.after ?? []).flatMap((ref) => ("row" in ref ? [ref.row] : [])) : [];

/**
 * MPR-FR-SDHR, RMP-FR-KLYF, DPR-FR-SEAJ: the tasks that name `featureKey` as
 * their feature, each one after the ones of them that it waits for.
 */
export function orderedTaskRows(proposal: MapPlanProposal, featureKey: string): TaskRow[] {
  const rows = changesOf(proposal, featureKey);
  const ordered: TaskRow[] = [];
  while (ordered.length < rows.length) {
    const left = rows.filter((r) => !ordered.includes(r));
    // A loop of the order has no first row, so its rows keep the proposal order.
    ordered.push(left.find((r) => rowsBefore(r).every((key) => !left.some((l) => l.key === key))) ?? left[0]);
  }
  return ordered;
}

/** The feature row of the package that holds `rowKey`, or null where the row is in none. */
export function packageOfRow(proposal: MapPlanProposal, rowKey: string): MapPlanRow | null {
  const row = proposal.rows.find((r) => r.key === rowKey);
  if (!row) return null;
  const key = row.kind === "new_draft" ? row.fields.parentRow : row.kind === "create_issue" ? row.key : undefined;
  const feature = proposal.rows.find((r) => r.key === key && r.kind === "create_issue");
  return feature && changesOf(proposal, feature.key).length > 0 ? feature : null;
}

/** MPV-FR-DSCA: whether a Go on the package still has a row to accept. */
export function packageIsOpen(proposal: MapPlanProposal, feature: MapPlanRow): boolean {
  if (feature.state === "rejected") return false;
  return [feature, ...changesOf(proposal, feature.key)].some((r) => r.state === "waiting");
}

type PackageStore = Pick<MapPlanReviewStore, "proposalOf" | "viewOf" | "draftOf" | "baseOf">;

/** The scope of a Go on a package, with the draft edits of its rows. */
export function packageScope(store: PackageStore, held: MapPlanProposal, featureKey: string): Extract<GoScope, { kind: "package" }> {
  const view = store.viewOf(held);
  const edits: { rowKey: string; edits: RowEdits }[] = [];
  for (const row of view.rows.filter((r) => r.key === featureKey || changesOf(view, featureKey).includes(r as TaskRow))) {
    const agentRow = held.rows.find((r) => r.key === row.key)!;
    const own = acceptEdits(agentRow, store.draftOf(held.id, row.key), store.baseOf(held.id, row.key));
    if (own && row.state === "waiting") edits.push({ rowKey: row.key, edits: own });
  }
  return { kind: "package", discussionId: held.discussionId, proposalId: held.id, rowKey: featureKey, edits };
}

/** Open the Go window on a package, with the draft edits of its rows. */
export function openPackageGo(store: PackageStore, discussionId: string, proposalId: string, featureKey: string): boolean {
  const held = store.proposalOf(discussionId, proposalId);
  if (!held) return false;
  const view = store.viewOf(held);
  const feature = view.rows.find((r) => r.key === featureKey);
  if (!feature) return false;
  const texts = new Map<string, { name: string; text: string }>();
  for (const row of [feature, ...changesOf(view, featureKey)]) {
    const body = row.kind === "create_issue" || row.kind === "new_draft" ? row.fields.body : "";
    texts.set(row.key, { name: rowTitle(row), text: body ?? "" });
  }
  const milestoneKey = feature.kind === "create_issue" ? feature.fields.milestoneRow : null;
  const milestone = view.rows.find((r) => r.key === milestoneKey && r.state === "waiting");
  const target = feature.kind === "create_issue" ? feature.fields.milestone : undefined;
  openGo({
    ...(milestone ? { milestone: rowTitle(milestone) } : {}),
    ...(target ? { milestoneId: typeof target.number === "number" ? `milestone-${target.number}` : String(target.number) } : {}),
    scope: packageScope(store, held, featureKey),
    name: rowTitle(feature),
    texts,
  });
  return true;
}

/**
 * INB-FR-MMGR: open the Go window on a package that no open tab holds. The
 * texts come from the stored proposal, so the window shows what the Go accepts.
 */
export async function openProposedGo(scope: Extract<GoScope, { kind: "package" }>): Promise<void> {
  const { discussionId, proposalId, rowKey } = scope;
  try {
    const held = (await api.listMapPlanProposals(discussionId)).find((p) => p.id === proposalId) ?? null;
    const stored = { proposalOf: () => held, viewOf: (p: MapPlanProposal) => p, draftOf: () => undefined, baseOf: () => null };
    if (openPackageGo(stored, discussionId, proposalId, rowKey)) return;
    showFactoryRefusal("Go not opened", { code: "unknown_item", message: "The proposal holds this feature no more." });
  } catch (e) {
    logWarn(["frontend"], "package go not opened", { code: factoryErrorCode(e) });
    showFactoryRefusal("Go not opened", e);
  }
}
