/**
 * The pure parts of the task tab (`CRA-task-approval.md`):
 * the badge of a row, the count line, the next row to approve, the place and
 * kind of the text of a task, and the words of each refusal.
 */
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import type { TaskText, FactoryItem } from "../../../types";

/** CRA-FR-OHWR: the badge of a row. */
export type TaskBadge = "approved" | "to approve" | "scope changed" | "no text";

export function taskBadge(item: FactoryItem): TaskBadge {
  if (!item.taskText) return "no text";
  if (item.approval === "approved") return "approved";
  if (item.approval === "scope_changed") return "scope changed";
  return "to approve";
}

/** The tone class of a badge (CRA layout notes). */
export function badgeClass(badge: TaskBadge): string {
  switch (badge) {
    case "approved":
      return "badge badge--ok";
    case "to approve":
      return "badge badge--accent";
    case "scope changed":
      return "badge badge--warn";
    case "no text":
      return "badge";
  }
}

/** CRA-FR-DICC: `N tasks in the plan · N approved`, then `· N not in the plan` where any. */
export function countLine(items: readonly FactoryItem[], unpublished = 0): string {
  const approved = items.filter((i) => taskBadge(i) === "approved").length;
  const line = `${items.length} ${items.length === 1 ? "task" : "tasks"} in the plan · ${approved} approved`;
  return unpublished > 0 ? `${line} · ${unpublished} not in the plan` : line;
}

/** CRA-FR-RCBB: the row id of a task that is not in the plan, apart from each item id. */
export const unpublishedRowId = (taskId: string): string => `task:${taskId}`;

/** CRA-FR-RCBB: the task id of such a row id, or null for the row of a plan item. */
export const taskOfRowId = (rowId: string | null): string | null =>
  rowId?.startsWith("task:") ? rowId.slice("task:".length) : null;

/** CRA-FR-RCBB: the mark of a task that is not in the plan. */
export const NOT_IN_PLAN_MARK = "not in the plan";

/** CRA-FR-RFPI: the button at the foot of the list, and the act of the dialog without its ellipsis. */
export function createTasksLabel(count: number, unfinished: boolean): string {
  if (unfinished) return "Finish adding to the plan…";
  return count === 1 ? "Add task to the plan…" : `Add ${count} tasks to the plan…`;
}

/** CRA-FR-UZPE: the name of the dialog. */
export function createTasksTitle(count: number, featureName: string): string {
  return `Add ${count} ${count === 1 ? "task" : "tasks"} of ${featureName} to the plan`;
}

/** CRA-FR-IVNM: a refusal, or the failure that stopped the action, in words. */
export function createRefusal(reason: unknown): string {
  switch (factoryErrorCode(reason)) {
    case "stale_plan":
      return STALE_PLAN;
    case "order_cycle":
      return "These tasks wait for each other.";
    case "nothing_to_create":
      return "All tasks of this feature are in the plan.";
    case "delivered_outside":
      return "GitHub reports this feature as done.";
    case "unknown_task":
      return "One of these tasks is no longer part of this feature. Close this and open it again.";
    default:
      return factoryErrorMessage(reason);
  }
}

/** CRA-FR-JPVI / RMP-FR-ECNC: the text that asks the planning agent for the tasks of a feature. */
export function planRequest(featureName: string): string {
  return `Plan the tasks of "${featureName}". Use as few as the work allows, and say why.`;
}

/**
 * Whether a row waits for an approval of the author. A row that GitHub reports
 * as done takes no approval (`FOR-factory-orchestrator.md` FOR-FR-RBYU).
 */
export const waitsForApproval = (item: FactoryItem): boolean => {
  if (item.deliveredOutside) return false;
  const badge = taskBadge(item);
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

/** CRA-FR-BMKK: the place of the text of a task. */
export function taskPath(ref: TaskText): string {
  return ref.kind === "task" ? `.synthesis/drafts/${ref.taskId}` : `openspec/changes/${ref.change}`;
}

/** CRA-FR-BMKK: the kind of the text of a task in words. */
export function taskKind(ref: TaskText): string {
  return ref.kind === "task" ? "task" : "OpenSpec change";
}

/** CRA-FR-XXEZ: the words of a stale plan. */
export const STALE_PLAN = "The plan changed since you read it. The tab read it again. Nothing was applied.";

/** CRA-FR-BMYQ: a refusal of an approval, in words. */
export function approvalRefusal(reason: unknown): string {
  switch (factoryErrorCode(reason)) {
    case "stale_plan":
      return STALE_PLAN;
    case "no_text":
      return "This task has no text yet";
    case "not_approvable":
      return "This item cannot be approved";
    default:
      return "The approval was refused.";
  }
}

/** CRA-FR-GIPY: a refusal of a link, in words. */
export function linkRefusal(reason: unknown): string {
  switch (factoryErrorCode(reason)) {
    case "unknown_task":
      return "This task is not in the project. Choose another task.";
    case "unknown_change":
      return "No OpenSpec change of this name is in openspec/changes/.";
    case "not_approvable":
      return "This item cannot take a task text.";
    default:
      return "The link was refused.";
  }
}

/** CRA-FR-BBIN. */
export const SCOPE_LINE = "A change of scope resets the approval. A change of order keeps it.";
