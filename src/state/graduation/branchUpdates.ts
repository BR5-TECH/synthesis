/**
 * The branch updates of a run, in the words of the timeline
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-BUPD,
 * `../../../specifications/core/RBU-run-branch-update.md` RBU-FR-MZEC).
 */

import type { BranchUpdate, GraduationRun } from "../../types/graduation";

/** The typed codes of RBU-FR-OMEF that have words of their own. */
const FAILURES: Record<string, string> = {
  no_remote: "the repository has no remote",
  no_source_branch: "the run has no branch to update from",
  remote_branch_missing: "the remote does not have this branch",
  fetch_failed: "the fetch did not succeed",
  fetch_timed_out: "the fetch took too long",
  github_token_selection_required: "no GitHub token is selected for the project",
  github_token_missing: "the GitHub token of the project is missing",
  invalid_token: "GitHub did not accept the token",
  would_overwrite: "the update would overwrite files that Git does not keep",
  merge_failed: "the merge did not succeed",
  unsupported_conflict: "Git cannot merge a link, a submodule, or a file against a folder",
};

export function updatesOfPass(run: GraduationRun, pass: number): BranchUpdate[] {
  return (run.branchUpdates ?? []).filter((update) => update.pass === pass);
}

/** RTL-FR-BUPD: the source branch and the result of one update, in words. */
export function branchUpdateSentence(update: BranchUpdate): string {
  const head = update.sourceBranch ? `Update from ${update.sourceBranch}` : "Branch update";
  if (update.result === "up_to_date") return `${head}: nothing new.`;
  if (update.result === "failed") {
    const code = update.failure ?? "";
    const reason = FAILURES[code] ?? code;
    return reason ? `${head}: failed, ${reason}.` : `${head}: failed.`;
  }
  return update.conflictingPaths.length > 0 ? `${head}: merged, with conflicts.` : `${head}: merged.`;
}
