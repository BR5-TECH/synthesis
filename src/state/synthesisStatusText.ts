/**
 * The words of the synthesis status control (`SSC-synthesis-status-chrome.md`).
 * Pure functions of the status, so the control and its tests share one source.
 */
import type { SynthesisStatus } from "../types";

/** SSC-FR-NBVE / SSC-FR-RJHO: the control text. Empty while nothing needs saying. */
export function synthesisStatusText(status: SynthesisStatus | null): string {
  if (status === null) return "";
  const { migration, sync } = status;
  if (migration.state === "running") {
    return migration.step
      ? `Moving drafts to the synthesis branch: ${migration.step}`
      : "Moving drafts to the synthesis branch";
  }
  if (migration.state === "blocked" && migration.blocker) {
    return migration.blocker.message;
  }
  switch (sync.state) {
    case "conflict":
      return "Drafts conflict with the remote";
    case "failed":
      return "Drafts not pushed, will retry";
    case "pushing":
      return "Pushing drafts";
    case "pending":
      return sync.pendingCommits === 1
        ? "1 draft change not pushed"
        : `${sync.pendingCommits} draft changes not pushed`;
    default:
      return "";
  }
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

/** SSC-FR-WQAN: the migration state, in words. */
export function synthesisMigrationWords(
  state: SynthesisStatus["migration"]["state"],
): string {
  switch (state) {
    case "running":
      return "Moving drafts to the synthesis branch";
    case "blocked":
      return "The move to the synthesis branch is blocked";
    case "done":
      return "Drafts are on the synthesis branch";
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
      return "All drafts are pushed";
    case "pending":
      return "Drafts wait to be pushed";
    case "pushing":
      return "Pushing drafts";
    case "failed":
      return "Drafts are not pushed";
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
