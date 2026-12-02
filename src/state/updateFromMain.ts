/**
 * The words and the toasts of an update from main
 * (`specifications/ui/UFM-update-from-main.md` UFM-FR-TJBK,
 * `specifications/ui/NTF-notifications.md` NTF-FR-UPZA, NTF-FR-UHHJ).
 */
import { logDebug } from "../logging";
import {
  PULL_ERRORS,
  type PullReconcileOutcome,
  type PullStrategy,
} from "../types";
import { pullErrorText } from "./pullText";
import { showToast } from "./toasts";

/** NTF-FR-UPZA: the key of the update toast. A second update replaces the first. */
export const UPDATE_RESULT_KEY = "update-from-main-result";

/** NTF-FR-UPZA: the label of the link to the run that reconciles a conflict. */
export const OPEN_IN_RUNS = "Open in Runs…";

/**
 * The typed code at the head of an error, for a log record. The detail after
 * the colon can carry the author's paths, and a record never holds those.
 */
export function errorCode(e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  return raw.split(":")[0].trim();
}

/** NTF-FR-UHHJ: the typed cause of an update that did not land, in words. */
export function updateErrorText(error: string, defaultBranch: string): string {
  const code = error.split(":")[0].trim();
  switch (code) {
    case PULL_ERRORS.tipsMoved:
      return `The branch or ${defaultBranch} moved since the update was shown. Open the update again.`;
    case PULL_ERRORS.rebaseRewritesPublished:
      return "A rebase would rewrite commits that are already on the remote. Merge keeps them.";
    case PULL_ERRORS.branchIsDefault:
      return `The branch is ${defaultBranch} itself — there is nothing to update from.`;
    case PULL_ERRORS.defaultRefMissing:
      return `The remote ${defaultBranch} is not known yet. Pull, then try again.`;
    case PULL_ERRORS.unknownWorktree:
      return "That worktree is no longer part of the repository.";
    case PULL_ERRORS.worktreeMissing:
      return "The folder of that worktree is gone.";
    case PULL_ERRORS.branchBelongsToWorkStream:
      return "That worktree is a work stream's copy. Use Update stream for it.";
    default:
      return pullErrorText(error)
        .replace(/The pull/g, "The update")
        .replace(/Pull again/g, "Update again")
        .replace(/pull again/g, "update again")
        .replace(/nothing was pulled/g, "nothing was updated");
  }
}

/** The context the toast words name. */
export interface UpdateContext {
  branch: string;
  defaultBranch: string;
  strategy: PullStrategy;
}

/** NTF-FR-UHHJ: an Error toast that names why the update did not land. */
export function showUpdateFailure(body: string): void {
  logDebug(["frontend"], "update from main toast", { level: "Error" });
  showToast(
    {
      key: UPDATE_RESULT_KEY,
      level: "Error",
      title: "Update failed",
      body,
      address: null,
    },
    { priority: true },
  );
}

/** NTF-FR-UPZA / NTF-FR-UHHJ: the toast for an update that returned. */
export function showUpdateOutcome(
  outcome: PullReconcileOutcome,
  context: UpdateContext,
  onOpenRun: (runId: string) => void,
): void {
  const { branch, defaultBranch, strategy } = context;
  if (outcome.state === "merged" || outcome.state === "rebased") {
    logDebug(["frontend"], "update from main toast", { level: "Info" });
    const how =
      strategy === "merge"
        ? `Merged ${defaultBranch} into ${branch}.`
        : `Rebased ${branch} onto ${defaultBranch}.`;
    showToast(
      { key: UPDATE_RESULT_KEY, level: "Info", title: "Branch updated", body: how, address: null },
      { priority: true },
    );
    return;
  }
  if (outcome.state === "handed_to_run" && outcome.runId) {
    const runId = outcome.runId;
    logDebug(["frontend"], "update from main toast", { level: "Info", handedToRun: true });
    showToast(
      {
        key: UPDATE_RESULT_KEY,
        level: "Info",
        title: "Update needs reconciliation",
        body: `Git could not settle every conflict, so the run “${outcome.runTitle ?? ""}” reconciles them. Nothing changes until its review lets the result through.`,
        address: null,
        link: { label: OPEN_IN_RUNS, onActivate: () => onOpenRun(runId) },
      },
      { priority: true },
    );
    return;
  }
  showUpdateFailure(updateErrorText(outcome.error ?? "", defaultBranch));
}
