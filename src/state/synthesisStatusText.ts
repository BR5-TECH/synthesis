/**
 * The words of the synthesis status control (`SSC-synthesis-status-chrome.md`).
 * Pure functions of the status, so the control and its tests share one source.
 */
import type { SynthesisOldCopies, SynthesisStatus } from "../types";

/** SSC-FR-NBVE / SSC-FR-RJHO: the control text. Empty while nothing needs saying. */
export function synthesisStatusText(status: SynthesisStatus | null): string {
  if (status === null) return "";
  const { migration, sync } = status;
  if (migration.state === "running") {
    return migration.step
      ? `Moving tasks to the synthesis branch: ${migration.step}`
      : "Moving tasks to the synthesis branch";
  }
  if (migration.state === "blocked" && migration.blocker) {
    return migration.blocker.message;
  }
  switch (sync.state) {
    case "conflict":
      return "Tasks conflict with the remote";
    case "waiting":
      return "A newer task waits";
    case "failed":
      return "Tasks not pushed, will retry";
    case "pushing":
      return "Pushing tasks";
    case "pending":
      if (sync.pendingCommits === 0) break;
      return sync.pendingCommits === 1
        ? "1 commit not pushed"
        : `${sync.pendingCommits} commits not pushed`;
  }
  if (migration.oldCopies) return `Old task copies on ${migration.oldCopies.base}`;
  const held = sync.heldTasks ?? 0;
  if (held === 0) return "";
  // SSC-FR-UJQC
  return held === 1
    ? "1 task only on this machine"
    : `${held} tasks only on this machine`;
}

/** SSC-FR-PGLB: the reason of a failed push, in words. */
export function synthesisReasonWords(reason: string): string {
  switch (reason) {
    case "no_identity":
      return "Git has no author name or email";
    case "auth":
      return "The remote refused the sign-in";
    case "network":
      return "The remote cannot be reached";
    case "remote_rejected":
      return "The remote rejected the push";
    case "remote_ref_conflict":
      return "The remote holds a branch under synthesis/";
    default:
      return "The push failed";
  }
}

/** SSC-FR-NMZV: the sentence of the conflict state. */
export const SYNTHESIS_CONFLICT_ACTION =
  "Resolve the merge in the worktree named synthesis-store with Git. Sync resumes when the merge ends.";

/** SSC-FR-BDZN: what the held tasks are. */
export function synthesisHeldTasksWords(held: number): string {
  return held === 1
    ? "1 task has changes that are only on this machine."
    : `${held} tasks have changes that are only on this machine.`;
}

/** SSC-FR-OQXL: the sentence of the waiting state. */
export const SYNTHESIS_WAITING_ACTION =
  "A teammate changed a task that you also changed. Your text stays as it is. Share your tasks to receive theirs.";

/** SSC-FR-MJKT: where the tasks are, and what the code branch still tracks. */
export function synthesisOldCopiesWords({ base, count }: SynthesisOldCopies): string {
  const copies =
    count === 1
      ? "1 old copy that the application does not use"
      : `${count} old copies that the application does not use`;
  return `Your tasks are safe on the synthesis branch. ${base} still tracks ${copies}.`;
}

/** SSC-FR-KEGU: what to do with the branch that removes the old copies. */
export function synthesisRemovalBranchWords(branch: string): string {
  return `The branch ${branch} removes them. Open a pull request from it.`;
}

/** SSC-FR-WQAN: the migration state, in words. */
export function synthesisMigrationWords(
  state: SynthesisStatus["migration"]["state"],
): string {
  switch (state) {
    case "running":
      return "Moving tasks to the synthesis branch";
    case "blocked":
      return "The move to the synthesis branch is blocked";
    case "done":
      return "Tasks are on the synthesis branch";
    case "adopted":
      return "The synthesis branch of the remote is in use";
    default:
      return "No move to the synthesis branch is needed";
  }
}

/** SSC-FR-WQAN: the sync state, in words. */
export function synthesisSyncWords(
  state: SynthesisStatus["sync"]["state"],
): string {
  switch (state) {
    case "local_only":
      return "Saved on the synthesis branch, no remote is set";
    case "synced":
      return "All shared changes are pushed";
    case "pending":
      return "Tasks wait to be pushed";
    case "pushing":
      return "Pushing tasks";
    case "failed":
      return "Tasks are not pushed";
    case "waiting":
      return "The remote has a newer task";
    case "conflict":
      return "The remote branch conflicts";
    default:
      return "The synthesis branch is not in use";
  }
}

/** SSC-FR-WQAN: the time of the last attempt, or null when it is not a time. */
export function synthesisAttemptTime(iso: string | undefined): string | null {
  if (!iso) return null;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}
