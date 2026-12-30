/**
 * The live turn of a run and the permissions it waits on
 * (`../../../specifications/ui/RSG-run-steering.md`).
 *
 * Pure: everything here is read from the run as the backend reports it.
 */

import type { GraduationRun, PendingPermission } from "../../types/graduation";

/** RSG-FR-YKGB: the permission requests of the run, in the order they came. */
export function pendingPermissionsOf(run: GraduationRun): PendingPermission[] {
  return run.pendingPermissions ?? [];
}

/**
 * RSG-FR-GTLH / GRU-FR-YBHX: whether the run's turn waits for the author's
 * permission. Only a run that does agent work holds a pending permission.
 */
export function waitsForPermission(run: GraduationRun): boolean {
  return (
    (run.state === "working" || run.state === "reviewing" || run.state === "proving") &&
    pendingPermissionsOf(run).length > 0
  );
}

/** RSG-FR-GTLH: the words the condition line adds while a permission waits. */
export const PERMISSION_WAIT_WORDS = "waiting for your permission";

/** RSG-FR-JKVA: the stage a turn kind belongs to, in words. */
export function turnStageWord(turnKind: string): string {
  switch (turnKind) {
    case "work":
    case "merge_work":
      return "Work";
    case "review":
    case "merge_review":
      return "Review";
    case "semantic_rebase":
      return "Rebase";
    case "pr_maintenance":
      return "Pull request";
    case "drift_check":
      return "Drift check";
    default: {
      const words = turnKind.replace(/_/g, " ");
      return words.charAt(0).toUpperCase() + words.slice(1);
    }
  }
}

/** RSG-FR-VQDN: how the button of a permission option renders. */
export type PermissionButtonTone = "allow_primary" | "allow_secondary" | "reject" | "neutral";

/**
 * RSG-FR-VQDN: `allow_once` is the primary allow button and `allow_always` the
 * secondary one. Both reject kinds are reject buttons. A kind this build does
 * not know renders as a neutral button.
 */
export function permissionButtonTone(kind: string): PermissionButtonTone {
  switch (kind) {
    case "allow_once":
      return "allow_primary";
    case "allow_always":
      return "allow_secondary";
    case "reject_once":
    case "reject_always":
      return "reject";
    default:
      return "neutral";
  }
}

/** RSG-FR-GTLH: the line that replaces a card whose request ended. */
export const PERMISSION_ENDED_LINE =
  "This permission request ended before your answer reached the agent.";
