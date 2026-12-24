/**
 * The pure parts of the merge decision tab (`MGD-merge-decision.md`): the tab
 * label, the words of the pull request bar, the fact line, the words of a
 * `pr_note`, and what a pull request that merged unblocks. The tab merges
 * nothing: the pull request merges on GitHub.
 */
import type {
  BehaviorCheck,
  FactoryItem,
  GraduationRun,
  PullRequestNote,
  RunPullRequest,
  RunPullRequestStatus,
} from "../../../types";
import { attemptsWords, waitReasonWords } from "../../../state/graduation/assist";
import { isWorkDone } from "../../../types/graduation";

/** MGD-FR-CPMO: the label of the tab. */
export function mergeTabLabel(cite: string): string {
  return cite ? `Proof · ${cite}` : "Proof";
}

/** MGD-FR-EYSK: the words of the pull request bar. */
export function barStatement(pr: RunPullRequest | null): string {
  if (!pr) return "No pull request yet";
  switch (pr.state) {
    case "open":
      return `Pull request #${pr.number} is open`;
    case "merged":
      return `Pull request #${pr.number} is merged`;
    case "closed":
      return `Pull request #${pr.number} is closed`;
  }
}

/** MGD-FR-EYSK: the review verdicts as `review N of M ready`. */
export function reviewWords(run: GraduationRun | null): string {
  const rows = (run?.observability?.passes ?? []).filter((pass) => pass.verdict);
  if (rows.length === 0) return "no review verdict";
  const ready = rows.filter((r) => r.verdict === "ready").length;
  return `review ${ready} of ${rows.length} ready`;
}

/**
 * MGD-FR-EYSK: the state of the checks. A run completes only after its checks
 * pass (GRD check gate), so a completed run reports them as passed.
 */
export function checksWords(run: GraduationRun | null): string {
  if (!run) return "checks not read";
  return isWorkDone(run) ? "checks pass" : "checks not finished";
}

/**
 * MGD-FR-XKAW: why a waiting run, or a run that works on an attempt of
 * assisted work, waits, and the attempts it used. Null for every other run.
 */
export function assistWords(run: GraduationRun | null): string | null {
  const assist = run?.assist;
  if (!run || !assist || (run.state !== "waiting" && !assist.attempt)) return null;
  const parts = [
    assist.waitReason ? waitReasonWords(assist.waitReason) : null,
    assist.attemptLimit > 0 ? attemptsWords(assist.attemptsUsed, assist.attemptLimit) : null,
  ].filter((part): part is string => part !== null);
  return parts.length === 0 ? null : `Assisted work: ${parts.join(" · ")}`;
}

/**
 * MGD-FR-EYSK: the one fact line of the bar: the task branch, the target
 * branch, the commits, the verdicts, and the checks. A part that is not known
 * is left out.
 */
export function factLine(input: {
  taskBranch: string | null;
  base: string | null;
  commits: number | null;
  run: GraduationRun | null;
}): string {
  const commits =
    input.commits === null ? "commits not read" : `${input.commits} ${input.commits === 1 ? "commit" : "commits"}`;
  const branches =
    input.taskBranch && input.base
      ? `${input.taskBranch} → ${input.base}`
      : (input.taskBranch ?? (input.base ? `→ ${input.base}` : null));
  return [branches, commits, reviewWords(input.run), checksWords(input.run)].filter(Boolean).join(" · ");
}

/** MGD-FR-LZFV: what the review found, in one line. */
export function behaviorWords(behaviors: readonly BehaviorCheck[]): string {
  const all = behaviors.length;
  const open = behaviors.filter((b) => b.state === "not_clear").length;
  const noun = all === 1 ? "behavior" : "behaviors";
  return open === 0 ? `${all} ${noun} confirmed` : `${all - open} of ${all} ${noun} confirmed, ${open} not clear`;
}

/** The item ids that wait on `itemId` and so unblock when it merges. */
export function unblocked(items: readonly FactoryItem[], itemId: string): string[] {
  return items
    .filter((i) => i.waitsOn.includes(itemId) && i.status !== "merged" && i.status !== "dropped")
    .map((i) => i.itemId);
}

/** MGD-FR-EAYS: what a pull request that merged says: its target branch and the items it unblocks. */
export function mergedLine(base: string | null, unblocks: readonly string[]): string {
  const into = base ? `It merged into ${base}.` : "It merged.";
  const next = unblocks.length === 0 ? "No task waits on it." : `It unblocks ${unblocks.join(", ")}.`;
  return `${into} ${next}`;
}

/** MGD-FR-EKHS: what a pull request that closed says. */
export const CLOSED_LINE = "It closed with no merge. The task branch stays.";

/** MGD-FR-MJJU: the reason of a run that has a `pr_note`, in words. */
export function noteWords(note: PullRequestNote): string {
  switch (note) {
    case "no_remote":
      return "The project has no remote. The branch is not pushed. Open the pull request by hand.";
    case "not_github":
      return "The remote is not on GitHub. The branch is pushed. Open the pull request by hand.";
    case "no_token":
      return "No GitHub token is set for this project. The branch is pushed. Add a token, then create the pull request.";
    case "push_failed":
      return "The push of the task branch failed. No pull request was made.";
    case "create_failed":
      return "GitHub did not create the pull request. The branch is pushed.";
    case "archive_refused":
      return "The archive step was refused. The work stays on the task branch.";
  }
}

/** MGD-FR-DQNE: why **Open pull request** is disabled. */
export const NO_PULL_REQUEST_REASON = "The task has no pull request yet.";

/** MGD-FR-ANGW: the line of a read that failed. The last state stays. */
export const READ_FAILED_LINE = "The state could not be read. The last state stays.";

/** MGD-FR-LVQK: what happened in another surface, in words. Null while the task waits for its pull request. */
export function closedElsewhere(item: FactoryItem | null): string | null {
  if (!item) return "The task is no longer in the plan.";
  switch (item.status) {
    case "awaiting_merge":
    case "merged":
      return null;
    case "running":
    case "waiting":
    case "ready":
    case "held":
      return "The task was sent back. A new run of the task starts on its task branch.";
    default:
      return "The task no longer waits for a pull request.";
  }
}

/** MGD-FR-MWJB: what Send back does, under its question. */
export const SEND_BACK_LINE = "The task branch stays. A new run corrects the work with this text. Nothing is written to a main branch.";

/** The pull request that the bar shows, from the answer of the read. */
export const pullRequestOf = (status: RunPullRequestStatus | null): RunPullRequest | null => status?.pullRequest ?? null;
