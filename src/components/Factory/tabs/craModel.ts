/**
 * The pure parts of the change request tab (`CRA-change-request-approval.md`):
 * the badge of a row, the count line, the next row to approve, the place and
 * kind of a change request, and the words of each refusal.
 */
import { factoryErrorCode } from "../../../state/factoryErrors";
import type { ChangeRequestRef, FactoryItem } from "../../../types";

/** CRA-FR-OHWR: the badge of a row. */
export type CrBadge = "approved" | "to approve" | "scope changed" | "no change request";

export function crBadge(item: FactoryItem): CrBadge {
  if (!item.changeRequest) return "no change request";
  if (item.approval === "approved") return "approved";
  if (item.approval === "scope_changed") return "scope changed";
  return "to approve";
}

/** The tone class of a badge (CRA layout notes). */
export function badgeClass(badge: CrBadge): string {
  switch (badge) {
    case "approved":
      return "badge badge--ok";
    case "to approve":
      return "badge badge--accent";
    case "scope changed":
      return "badge badge--warn";
    case "no change request":
      return "badge";
  }
}

/** CRA-FR-DICC: `N change requests · N approved`, then `· N not published` where any. */
export function countLine(items: readonly FactoryItem[], unpublished = 0): string {
  const approved = items.filter((i) => crBadge(i) === "approved").length;
  const line = `${items.length} ${items.length === 1 ? "change request" : "change requests"} · ${approved} approved`;
  return unpublished > 0 ? `${line} · ${unpublished} not published` : line;
}

/** CRA-FR-RCBB: the row id of an unpublished change request, apart from each item id. */
export const unpublishedRowId = (draftId: string): string => `draft:${draftId}`;

/** CRA-FR-RCBB: the draft id of an unpublished row id, or null for a task row. */
export const draftOfRowId = (rowId: string | null): string | null =>
  rowId?.startsWith("draft:") ? rowId.slice("draft:".length) : null;

/** CRA-FR-KQLN: a refusal of a publication, in words. */
export function publishRefusal(reason: unknown): string {
  switch (factoryErrorCode(reason)) {
    case "publish_unsupported":
      return "This plan is not on GitHub.";
    case "unknown_draft":
      return "This draft is no longer a change request of this feature.";
    case "link_failed":
      return "The task is created, and its draft link failed. Link the draft with Link change request….";
    default:
      return "The publication was refused.";
  }
}

/**
 * Whether a row waits for an approval of the author. A row that GitHub reports
 * as done takes no approval (`FOR-factory-orchestrator.md` FOR-FR-RBYU).
 */
export const waitsForApproval = (item: FactoryItem): boolean => {
  if (item.deliveredOutside) return false;
  const badge = crBadge(item);
  return badge === "to approve" || badge === "scope changed";
};

/**
 * CRA-FR-FNIK: the next row after `fromId` that waits for an approval, from
 * the top again where none follows it. Null where no row waits.
 */
export function nextToApprove(items: readonly FactoryItem[], fromId: string | null): string | null {
  const at = fromId === null ? -1 : items.findIndex((i) => i.itemId === fromId);
  const rest = [...items.slice(at + 1), ...items.slice(0, Math.max(0, at + 1))];
  return rest.find((i) => i.itemId !== fromId && waitsForApproval(i))?.itemId ?? null;
}

/** CRA-FR-BMKK: the place of a change request. */
export function crPath(ref: ChangeRequestRef): string {
  return ref.kind === "draft" ? `.synthesis/drafts/${ref.draftId}` : `openspec/changes/${ref.change}`;
}

/** CRA-FR-BMKK: the kind of a change request in words. */
export function crKind(ref: ChangeRequestRef): string {
  return ref.kind === "draft" ? "draft" : "OpenSpec change";
}

/** CRA-FR-XXEZ: the words of a stale plan. */
export const STALE_PLAN = "The plan changed since you read it. The tab read it again. Nothing was applied.";

/** CRA-FR-BMYQ: a refusal of an approval, in words. */
export function approvalRefusal(reason: unknown): string {
  switch (factoryErrorCode(reason)) {
    case "stale_plan":
      return STALE_PLAN;
    case "no_change_request":
      return "This task has no change request yet";
    case "not_approvable":
      return "This item cannot be approved";
    default:
      return "The approval was refused.";
  }
}

/** CRA-FR-GIPY: a refusal of a link, in words. */
export function linkRefusal(reason: unknown): string {
  switch (factoryErrorCode(reason)) {
    case "unknown_draft":
      return "This draft is not in the project. Choose another draft.";
    case "unknown_change":
      return "No OpenSpec change of this name is in openspec/changes/.";
    case "not_approvable":
      return "This item cannot take a change request.";
    default:
      return "The link was refused.";
  }
}

/** CRA-FR-BBIN. */
export const SCOPE_LINE = "A change of scope resets the approval. A change of order keeps it.";
