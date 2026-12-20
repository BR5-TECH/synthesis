/**
 * The pure parts of the merge decision tab (`MGD-merge-decision.md`): the tab
 * label, the question and the fact line of the decision bar, the publication
 * choice, the words of an outcome, and the words of the write rows of a merge
 * that reaches a submodule (MGD-FR-XSUG, MGD-FR-ZQXT, MGD-FR-YUGW,
 * `MBW-main-branch-write.md` MBW-FR-OMDO).
 */
import type { FactoryItem, GraduationRun, MergeOutcome, MergePublication, MergeWrite } from "../../../types";
import { verdictRows } from "./frtModel";

/** MGD-FR-CPMO: the label of the tab. */
export function mergeTabLabel(cite: string): string {
  return cite ? `Proof · ${cite}` : "Proof";
}

/** MGD-FR-EYSK: the question of the decision bar. */
export function mergeQuestion(title: string, base: string): string {
  return `Merge ${title} into ${base}?`;
}

/** MGD-FR-EYSK: the review verdicts as `review N of M ready`. */
export function reviewWords(run: GraduationRun | null): string {
  const rows = run ? verdictRows(run) : [];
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
  return run.state === "completed" ? "checks pass" : "checks not finished";
}

/** MGD-FR-EYSK: the one fact line of the decision bar. */
export function factLine(input: {
  taskBranch: string;
  base: string;
  commits: number | null;
  run: GraduationRun | null;
}): string {
  const commits =
    input.commits === null ? "commits not read" : `${input.commits} ${input.commits === 1 ? "commit" : "commits"}`;
  return [`${input.taskBranch} → ${input.base}`, commits, reviewWords(input.run), checksWords(input.run)].join(" · ");
}

/** MGD-FR-BDLI: the publication choice, the merge commit first. */
export function publicationOptions(base: string): { value: MergePublication; label: string }[] {
  return [
    { value: "commit", label: `Merge commit on ${base}` },
    { value: "uncommitted", label: "Changes in base worktree" },
  ];
}

/** The item ids that wait on `itemId` and so unblock when it merges. */
export function unblocked(items: readonly FactoryItem[], itemId: string): string[] {
  return items.filter((i) => i.waitsOn.includes(itemId) && i.status === "waiting").map((i) => i.itemId);
}

/** MGD-FR-EAYS / MGD-FR-MJJU: the words of an outcome. */
export function outcomeLine(outcome: MergeOutcome, base: string, unblocks: readonly string[]): string {
  switch (outcome.result) {
    case "merged": {
      const next =
        unblocks.length === 0 ? "No task waits on it." : `It unblocks ${unblocks.join(", ")}.`;
      return `Merged into ${base}. ${next}`;
    }
    case "conflicted":
      return "The merge has a conflict. A merge run resolves it in its own worktree, and the decision comes back to your inbox after its review.";
    case "nothing_to_merge":
      return `The task branch holds nothing that ${base} does not hold. Nothing was written.`;
  }
}

/** MGD-FR-LVQK: what happened in another surface, in words. */
export function closedElsewhere(item: FactoryItem | null): string | null {
  if (!item) return "The task is no longer in the plan.";
  switch (item.status) {
    case "awaiting_merge":
      return null;
    case "merged":
      return "The task was merged in another surface.";
    case "running":
    case "waiting":
    case "ready":
    case "held":
      return "The task was sent back. A new run of the task starts on its task branch.";
    default:
      return "The task no longer waits for a merge.";
  }
}

/** MGD-FR-MWJB: the confirmation of Send back. */
export const SEND_BACK_LINE = "The task branch stays, and a new run of the task starts. Nothing is written to a main branch.";

/** MGD-FR-ZQXT: the line under several write rows. */
export const NOT_ATOMIC_LINE = "The writes are not one atomic step. If a later write fails, an earlier write stays merged.";

/** MGD-FR-XSUG: the name of a repository in a write row. */
export function repositoryName(write: MergeWrite): string {
  return write.repository === "" ? "this repository" : write.repository;
}

/** MGD-FR-XSUG: the words of one write row. */
export function writeRowLine(write: MergeWrite, taskBranch: string): string {
  const where = write.repository === "" ? write.branch : `${write.repository}/${write.branch}`;
  const files = write.files === null ? "" : ` · ${write.files} ${write.files === 1 ? "file" : "files"}`;
  return `${taskBranch} → ${where}${files}`;
}

/** MGD-FR-YUGW / MBW-FR-OMDO: a merge that wrote some main branches and then failed. */
export function partialFailure(writes: readonly MergeWrite[]): boolean {
  return writes.some((w) => w.state === "merged") && writes.some((w) => w.state === "failed");
}

/**
 * MGD-FR-YUGW / MBW-FR-OMDO: which main branches the merge wrote and which it
 * did not. A partial failure is a refusal of the backend, and it adds no merge
 * run (a conflict in a submodule is the author's to settle, GSM intent), so
 * the line does not say that a merge run was added. A merge again writes only
 * the branches that are not merged (GSM-FR-PQHS).
 */
export function partialLine(writes: readonly MergeWrite[]): string {
  const wrote = writes.filter((w) => w.state === "merged").map((w) => `${repositoryName(w)} ${w.branch}`);
  const not = writes.filter((w) => w.state !== "merged").map((w) => `${repositoryName(w)} ${w.branch}`);
  return `The merge wrote ${wrote.join(", ")} and did not write ${not.join(", ")}. Nothing was reverted. A new merge writes only what is not merged.`;
}

/** The words of the refusal codes that a submodule write gives as `<code>: <path>`. */
const REASON_WORDS: Record<string, (path: string) => string> = {
  member_conflict: (path) => `The merge into ${path} has a conflict. Settle it in ${path}, then merge again.`,
  member_commits_missing: (path) => `No checkout holds the commits of the task branch in ${path}.`,
  member_not_checked_out: (path) => `${path} has no checkout in the worktree of the base branch.`,
  detached_head: (path) => `The checkout of ${path} is on no branch.`,
  base_dirty: (paths) => `Changes that are not committed stop the merge: ${paths}.`,
};

/** MGD-FR-YUGW: the reason of a failed write row, in words. An unknown reason shows as it is. */
export function reasonWords(reason: string): string {
  const match = /^([a-z_]+): (.+)$/.exec(reason);
  const words = match ? REASON_WORDS[match[1]] : undefined;
  return match && words ? words(match[2]) : reason;
}
