/**
 * A package of a plan proposal (`MPR-map-plan-proposals.md` MPR-FR-SDHR): one
 * new feature with the change requests that name it. The surfaces give a Go on
 * it with the draft edits of the author (`MPV-map-proposal-review.md`
 * MPV-FR-DSCA, `RMP-roadmap-proposal.md` RMP-FR-DTPP).
 */
import type { MapPlanProposal, MapPlanRow, RowEdits } from "../../types";
import { openGo } from "../batchDecision";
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
  openGo({
    scope: { kind: "package", discussionId, proposalId, rowKey: featureKey, edits },
    name: rowTitle(feature),
    texts,
  });
  return true;
}
