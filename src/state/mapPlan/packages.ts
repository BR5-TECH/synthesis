/**
 * A package of a plan proposal (`MPR-map-plan-proposals.md` MPR-FR-SDHR): one
 * new feature with the change requests that name it, or one new defect with its
 * change request. The surfaces give a Go on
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

const changesOf = (proposal: MapPlanProposal, featureKey: string) =>
  proposal.rows.filter((r) => r.kind === "new_draft" && r.fields.parentRow === featureKey);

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

/** Open the Go window on a package, with the draft edits of its rows. */
export function openPackageGo(
  store: Pick<MapPlanReviewStore, "proposalOf" | "viewOf" | "draftOf" | "baseOf">,
  discussionId: string,
  proposalId: string,
  featureKey: string,
): boolean {
  const held = store.proposalOf(discussionId, proposalId);
  if (!held) return false;
  const view = store.viewOf(held);
  const feature = view.rows.find((r) => r.key === featureKey);
  if (!feature) return false;
  const texts = new Map<string, { name: string; text: string }>();
  const edits: { rowKey: string; edits: RowEdits }[] = [];
  for (const row of [feature, ...changesOf(view, featureKey)]) {
    const body = row.kind === "create_issue" ? row.fields.body : row.kind === "new_draft" ? row.fields.body : "";
    texts.set(row.key, { name: rowTitle(row), text: body ?? "" });
    const agentRow = held.rows.find((r) => r.key === row.key)!;
    const own = acceptEdits(agentRow, store.draftOf(proposalId, row.key), store.baseOf(proposalId, row.key));
    if (own && row.state === "waiting") edits.push({ rowKey: row.key, edits: own });
  }
  const milestoneKey = feature.kind === "create_issue" ? feature.fields.milestoneRow : null;
  const milestone = view.rows.find((r) => r.key === milestoneKey && r.state === "waiting");
  const target = feature.kind === "create_issue" ? feature.fields.milestone : undefined;
  openGo({
    ...(milestone ? { milestone: rowTitle(milestone) } : {}),
    ...(target ? { milestoneId: typeof target.number === "number" ? `milestone-${target.number}` : String(target.number) } : {}),
    scope: { kind: "package", discussionId, proposalId, rowKey: featureKey, edits },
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
