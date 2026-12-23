/**
 * The words of the review of a plan proposal (`MPV-map-proposal-review.md`).
 * Pure functions, so the surface and its tests read one source for each
 * sentence.
 */
import type { MapPlanProposal, MapPlanRow, RowChange } from "../../types";
import { closeReasonOf, isDraftRow } from "../../state/mapPlan/derive";

/**
 * MPV-FR-FUQG / MPV-FR-YEIH / MPV-FR-MSWT: the block of a waiting row in words,
 * or null. The block names what the row waits for: its parent or its milestone.
 */
export function blockWord(row: MapPlanRow): string | null {
  if (row.state !== "waiting" || row.blockedBy === null) return null;
  const what = row.blockedBy.on === "milestone" ? "milestone" : "parent";
  switch (row.blockedBy.reason) {
    case "waiting":
      return `Waiting for its ${what}`;
    case "rejected":
      return `Its ${what} was rejected`;
    case "failed":
      return `Its ${what} failed`;
  }
}

/** MPV-FR-MSCL: the state after a state change of a milestone, in words. */
export function milestoneStateWord(change: RowChange): string {
  return change.after === "closed" ? "closed" : "open";
}

/** MPV-FR-MSCL: the counts of the plan issues of a milestone, in words. */
export function milestoneCounts(closed: number, open: number): string {
  return `${closed} closed and ${open} open plan issues`;
}

/** MPV-FR-LYKS: the state after a close change, in words. */
export function closedWord(change: RowChange): string {
  return closeReasonOf(change) === "not_planned" ? "closed as not planned" : "closed as completed";
}

/** MPV-FR-WQKV: the text of the typed error of a failed row. */
export function errorText(row: MapPlanRow): string {
  const error = row.error;
  if (error === null) return "The change failed. Nothing was sent.";
  // MPV-FR-XNOL: a draft row sends nothing to GitHub.
  if (isDraftRow(row) && error.code === "changed_on_tracker") {
    const what = error.conflict?.field === "name" ? "name" : "text";
    return `The ${what} of the change was edited after the agent read it. Nothing was changed.`;
  }
  if (error.code === "change_unavailable") {
    return "This change is no longer a change request without a task. Nothing was changed.";
  }
  if (error.code === "changed_on_tracker") {
    // MPV-FR-WQKV: the field that is not as the agent read it, and what GitHub has now.
    if (error.conflict) {
      const { field, current } = error.conflict;
      const name = field === "body" ? "description" : field;
      return current
        ? `GitHub has “${current}” as the ${name} now. Nothing was sent.`
        : `The ${name} changed on GitHub after it was read. Nothing was sent.`;
    }
    const what = row.kind === "modify_milestone" ? "milestone" : "issue";
    return `GitHub refused the edit: the ${what} changed after it was read. Nothing was sent.`;
  }
  // MPV-FR-MSOK
  if (error.code === "milestone_title_taken") {
    return "Another milestone has this title. Nothing was sent.";
  }
  return error.message && error.message !== "" ? error.message : error.code;
}

/** MPV-FR-XNSC: what the strip says after the number of an issue that a failed create made. */
export function orphanSentence(onProject: boolean): string {
  return onProject ? "exists on GitHub." : "exists on GitHub and is not on the Project yet.";
}

/** MPV-FR-BCWB: the control that retries every row that failed for a temporary cause. */
export function retryFailedLabel(count: number): string {
  return `Retry failed (${count})`;
}

/** A field value as plain words, or the word for none. */
export function plainValue(value: unknown, none = "none"): string {
  if (value === null || value === undefined || value === "") return none;
  if (typeof value === "string" || typeof value === "number") return String(value);
  if (Array.isArray(value)) return value.length > 0 ? value.join(", ") : none;
  if (typeof value === "object") {
    const { title, name, number, issue } = value as Record<string, unknown>;
    if (typeof title === "string") return title;
    if (typeof name === "string") return name;
    if (typeof issue === "number") return `#${issue}`;
    if (typeof number === "number") return `#${number}`;
  }
  return none;
}

/** MPV-FR-CCDM: the label of a field, in the order the grid shows them. */
export const FIELD_ORDER: readonly { field: RowChange["field"]; label: string }[] = [
  { field: "title", label: "Title" },
  { field: "type", label: "Type" },
  { field: "milestone", label: "Milestone" },
  { field: "parent", label: "Parent" },
  { field: "status", label: "Status" },
  { field: "labels", label: "Labels" },
  { field: "release", label: "Release" },
  { field: "priority", label: "Priority" },
  { field: "hld", label: "HLD" },
  { field: "close", label: "State" },
];

/** MPV-FR-HSIW: the fields of a changed change request, in the order the grid shows them. */
export const DRAFT_FIELD_ORDER: readonly { field: RowChange["field"]; label: string }[] = [
  { field: "name", label: "Name" },
  { field: "after", label: "After" },
];

/** MPV-FR-MSKC: the fields of a milestone row, in the order the grid shows them. */
export const MILESTONE_FIELD_ORDER: readonly { field: RowChange["field"]; label: string }[] = [
  { field: "title", label: "Title" },
  { field: "description", label: "Description" },
  { field: "due", label: "Due" },
  { field: "state", label: "State" },
];

/** MPV-FR-PBAD: the count of rows, `4 issues` or `1 issue`. */
export function issueCount(proposal: MapPlanProposal): string {
  const milestones = proposal.rows.filter((r) => r.kind === "create_milestone" || r.kind === "modify_milestone").length;
  const changes = proposal.rows.filter(isDraftRow).length;
  const n = proposal.rows.length - milestones;
  // A proposal about changes alone holds no issue.
  if (changes > 0 && changes === proposal.rows.length) return `${changes} ${changes === 1 ? "change" : "changes"}`;
  const issues = `${n} ${n === 1 ? "issue" : "issues"}`;
  if (milestones === 0) return issues;
  const ms = `${milestones} ${milestones === 1 ? "milestone" : "milestones"}`;
  return n === 0 ? ms : `${issues}, ${ms}`;
}

/** MPV-FR-IZLJ: the line of the review bar when no row is pending. */
export function decidedLine(applied: number, rejected: number, failed: number): string {
  return `All rows decided: ${applied} applied, ${rejected} rejected${failed > 0 ? `, ${failed} failed` : ""}`;
}
