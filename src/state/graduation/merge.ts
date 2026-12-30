/**
 * What a pull run says about itself
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-HDPQ,
 * GRU-FR-JRMA, GRU-FR-QMWX, GRU-FR-PRNW, GRU-FR-PLFW).
 *
 * A pull run is a graduation run that carries `merge` data with a `pull`
 * subject. It has no task, so every sentence here names the local branch and
 * its source and none names a task (GRU-FR-ZKYU). No operation merges a
 * stream on the author's machine (per `../../../specifications/core/RPR-run-pull-request.md`
 * RPR-FR-SHYE), so a stream merge has no sentence here. Pure functions of a run
 * as the backend reports it.
 */

import type { GraduationMergeData, GraduationRun } from "../../types/graduation";
import { changeRunTitle } from "./openspecRuns";

/** GRD-FR-MRNQ: a run is a pull run when its record carries `merge` data. */
export function isMergeRun(run: GraduationRun): boolean {
  return Boolean(run.merge);
}

/** GRD-FR-PLSB: a merge run with a `pull` subject is a pull run. */
export function isPullRun(run: GraduationRun): boolean {
  return Boolean(run.merge?.pull);
}

/**
 * GRU-FR-HDPQ / GRU-FR-WEBM: the title of a run.
 *
 * A pull run's title is `merge.name`, and a PR summary run's is
 * `prSummary.name` (`Summarize <head>`). A drift run's is `drift.name` (GRU-FR-YREV). A task run's is its task's name.
 * They are never mixed: neither a pull run nor a PR summary run names a task.
 */
export function runTitle(run: GraduationRun): string {
  // GRU-FR-HABG / OCR-FR-FZVF: an OpenSpec change run's title is
  // `Apply <change>` or `Rework <change>`, where a task run names its task.
  return (
    run.prSummary?.name ??
    run.drift?.name ??
    run.merge?.name ??
    changeRunTitle(run) ??
    run.input?.draftName ??
    ""
  );
}

/**
 * GRU-FR-QMWX / GRU-FR-EMNV: the short form of `merge_branch_moved`, where the
 * text has no run to read the kind of pull from.
 */
export const MERGE_BRANCH_GONE_STATEMENT =
  "The local branch can no longer be read. Nothing was written. Pull again, or update again for a pull run from the default branch.";

/** GRU-FR-PLFW: what a pull run that failed on `merge_branch_moved` states. */
export const PULL_BRANCH_GONE_STATEMENT =
  "The local branch can no longer be read. Nothing was written. Pull again.";

/** GRU-FR-PLFW: what a pull run that failed on `unsupported_conflict` states. */
export const PULL_NEEDS_GIT_STATEMENT =
  "The local branch moved, and its new commits conflict in a way that a text edit cannot settle, such as a symbolic link or a submodule. Settle that conflict with Git. Nothing was written. Pull again.";

/** GRU-FR-PLFW: what a pull run that failed on `pull_target_changed` states. */
export const PULL_TARGET_CHANGED_STATEMENT =
  "The worktree no longer holds the branch this pull was for. Nothing was written. Pull again.";

/** GRU-FR-DBUS: what each blocker of a pull run's apply or restart states. */
export const MERGE_BLOCKER_SENTENCES: Record<string, string> = {
  merge_dirty_side:
    "A working copy holds uncommitted changes, so the pull could not be applied.",
  merge_guard_held:
    "Another update or pull holds the repository, so the pull could not be applied.",
  merge_apply_failed: "The application could not write the pull result.",
  merge_restart_failed:
    "The local branch moved, and the application could not restart the merge on its new commits.",
  // GRU-FR-PLFW: a pull run's rebase that could not reproduce what it settled.
  pull_rebase_unsettled:
    "The rebase could not reproduce the reconciled result. A merge pull can take it: discard the run, then pull again and choose Merge.",
};

/** GRU-FR-PLFW: the blocker sentence a pull run states instead of a stream's. */
const PULL_BLOCKER_SENTENCES: Record<string, string> = {
  merge_dirty_side:
    "The pull would overwrite uncommitted changes in the worktree, so it could not be applied.",
};

/** GRU-FR-DBUS / GRU-FR-PLFW: the sentence of an apply blocker of this run. */
export function mergeBlockerSentence(
  run: GraduationRun,
  code: string,
): string | undefined {
  if (isPullRun(run) && code in PULL_BLOCKER_SENTENCES) {
    return againWords(run, PULL_BLOCKER_SENTENCES[code]);
  }
  return MERGE_BLOCKER_SENTENCES[code];
}

/**
 * GRU-FR-PLFW: a pull run from the default branch tells the author to update
 * again, where a pull run from the upstream tells them to pull again.
 */
export function againWords(run: GraduationRun, sentence: string): string {
  if (run.merge?.pull?.source !== "default_branch") return sentence;
  return sentence
    .replace(/Pull again/g, "Update again")
    .replace(/pull again/g, "update again")
    .replace(/the pull was/g, "the update was")
    .replace(/this pull was/g, "this update was");
}

/** GRU-FR-DBUS: what every apply blocker says about what was and was not done. */
export const MERGE_BLOCKER_TAIL =
  "Nothing was written to either branch. No new pass is spent. Continue retries the apply.";

/** GRU-FR-DBUS: the tail of a blocker. A restart is no apply. */
export function mergeBlockerTail(code: string): string {
  return code === "merge_restart_failed"
    ? "Nothing was written to either branch. Continue tries the restart again."
    : MERGE_BLOCKER_TAIL;
}

/** GRU-FR-UKNC / GRU-FR-PRNW: the provenance line of a pull run. */
export function mergeProvenanceLine(run: GraduationRun): string {
  const merge = run.merge!;
  const pull = merge.pull;
  if (!pull) return `Pulls into the local branch “${merge.baseBranch}”.`;
  const worktree = run.directTarget?.worktreeName ?? pull.worktreePath;
  if (pull.source === "default_branch") {
    return `Updates the local branch “${pull.branch}” from “${pull.upstream}” in the worktree “${worktree}”.`;
  }
  return `Pulls “${pull.upstream}” into the local branch “${pull.branch}” in the worktree “${worktree}”.`;
}

/** GRU-FR-PRNW: the strategy a pull run holds, in place of the publication. */
export function pullStrategySentence(run: GraduationRun): string | null {
  const pull = run.merge?.pull;
  if (!pull) return null;
  return pull.strategy === "rebase"
    ? `The local commits are replayed onto “${pull.upstream}”.`
    : `The result is one merge commit of “${pull.upstream}” into “${pull.branch}”.`;
}

/**
 * RTL-FR-BOGV: what either side did to each path Git could not settle.
 *
 * Keyed by path. The change words are the backend's four (`created`,
 * `updated`, `deleted`, `unchanged`); a value it does not send reads as
 * unknown rather than as a guess.
 */
export function fateByPath(merge: GraduationMergeData): Record<string, string> {
  const fates: Record<string, string> = {};
  // RTL-FR-BOGV: a pull run names its upstream as the other side.
  const other = merge.pull?.upstream ?? "source";
  for (const conflict of merge.conflicts) {
    fates[conflict.path] =
      `${merge.baseBranch}: ${conflict.baseChange || "unknown"} · ${other}: ${conflict.streamChange || "unknown"}`;
  }
  return fates;
}

/**
 * GRU-FR-SUVY: that the merge restarted, for the latest restart. Null where no
 * branch moved.
 */
export function mergeRestartSentence(run: GraduationRun): string | null {
  const merge = run.merge;
  const restarts = merge?.restarts ?? [];
  const latest = restarts[restarts.length - 1];
  if (!merge || !latest) return null;
  const moved = [
    latest.previousBaseTip !== latest.baseTip ? merge.baseBranch : null,
    latest.previousStreamTip !== latest.streamTip ? merge.streamBranch : null,
  ]
    .filter((branch) => branch !== null)
    .map((branch) => `“${branch}”`);
  const work = merge.pull ? "pull" : "merge";
  const said = [
    `${moved.join(" and ") || "A branch"} got new commits, so the ${work} restarted on them and kept its earlier work.`,
  ];
  const redo = latest.redoPaths.length;
  if (redo > 0) said.push(`${redo} ${redo === 1 ? "path is" : "paths are"} done again.`);
  if (restarts.length > 1) said.push(`It restarted ${restarts.length} times.`);
  return said.join(" ");
}

/** GRU-FR-JRMA: a completed run whose base branch already held the stream. */
export function alreadyMergedSentence(run: GraduationRun): string | null {
  const merge = run.merge;
  if (merge?.result?.published !== "already_merged") return null;
  const source = merge.pull ? merge.pull.upstream : run.streamName;
  return `${merge.baseBranch} already held ${source}, so nothing was written.`;
}

/** GRU-FR-JRMA: the first seven characters of a commit id. */
export function shortCommit(id: string): string {
  return id.slice(0, 7);
}

/**
 * GRU-FR-JRMA: where the pull landed. Null before the run has a result, so a
 * run that is not `completed` renders none.
 */
export function mergeResultSentence(run: GraduationRun): string | null {
  const merge = run.merge;
  if (!merge?.result || run.state !== "completed") return null;
  const already = alreadyMergedSentence(run);
  if (already) return already;
  // GRU-FR-PRNW: a completed rebase names the tip it left the branch at.
  if (merge.result.published === "rebased") {
    const tip = shortCommit(merge.result.commit ?? "");
    return `Rebased: the local commits were replayed onto ${merge.pull?.upstream ?? merge.streamBranch}. ${merge.baseBranch} is at ${tip}.`;
  }
  if (merge.result.published === "commit") {
    return `Merged into ${merge.baseBranch} as a commit.`;
  }
  return `Merged into ${merge.baseBranch} and left as an uncommitted change in the worktree.`;
}

/**
 * GRU-FR-QYEE / GRU-FR-QMWX: the one line a failed run states.
 *
 * A pull run whose merge could not restart states why, in words this surface
 * owns, rather than the backend's own message.
 */
export function failureStatement(run: GraduationRun): string {
  if (run.merge?.pull && run.failure?.code === "merge_branch_moved") {
    return againWords(run, PULL_BRANCH_GONE_STATEMENT);
  }
  if (run.merge?.pull && run.failure?.code === "unsupported_conflict") {
    return againWords(run, PULL_NEEDS_GIT_STATEMENT);
  }
  if (run.merge?.pull && run.failure?.code === "pull_target_changed") {
    return againWords(run, PULL_TARGET_CHANGED_STATEMENT);
  }
  return run.failure?.message ?? "The run failed.";
}
