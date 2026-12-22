/**
 * What a merge run says about itself
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-HDPQ,
 * GRU-FR-NWEC, GRU-FR-JRMA, GRU-FR-QMWX, GRU-FR-PRNW,
 * GRU-FR-PLFW).
 *
 * A merge run is a graduation run that carries `merge` data. It has no draft,
 * so every sentence here names the stream and the base branch and none names a
 * draft (GRU-FR-ZKYU). A pull run is a merge run with a `pull` subject, and it
 * names its local branch and its upstream instead. Pure functions of a run as
 * the backend reports it.
 */

import type {
  GraduationMergeData,
  GraduationMergePublication,
  GraduationRun,
} from "../../types/graduation";
import { changeRunTitle } from "./openspecRuns";

/** GRD-FR-MRNQ: a run is a merge run when its record carries `merge` data. */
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
 * A merge run's title is `merge.name`, and a PR summary run's is
 * `prSummary.name` (`Summarize <head>`). A draft run's is its draft's name.
 * They are never mixed: neither a merge run nor a PR summary run names a draft.
 */
export function runTitle(run: GraduationRun): string {
  // GRU-FR-HABG / OCR-FR-FZVF: an OpenSpec change run's title is
  // `Apply <change>` or `Rework <change>`, where a draft run names its draft.
  return (
    run.prSummary?.name ?? run.merge?.name ?? changeRunTitle(run) ?? run.input?.draftName ?? ""
  );
}

/** GRU-FR-QMWX: what a merge run that failed on `merge_branch_moved` states. */
export const MERGE_BRANCH_GONE_STATEMENT =
  "The stream branch or the base branch can no longer be read. Nothing was written to either branch. Start the merge again from the work stream selector.";

/** GRU-FR-QMWX: what a merge run that failed on `unsupported_conflict` states. */
export const MERGE_NEEDS_GIT_STATEMENT =
  "A branch moved, and its new commits conflict in a way that a text edit cannot settle, such as a symbolic link or a submodule. Settle that conflict with Git. Nothing was written to either branch. Then start the merge again from the work stream selector.";

/** GRU-FR-PLFW: what a pull run that failed on `merge_branch_moved` states. */
export const PULL_BRANCH_GONE_STATEMENT =
  "The local branch can no longer be read. Nothing was written. Pull again.";

/** GRU-FR-PLFW: what a pull run that failed on `unsupported_conflict` states. */
export const PULL_NEEDS_GIT_STATEMENT =
  "The local branch moved, and its new commits conflict in a way that a text edit cannot settle, such as a symbolic link or a submodule. Settle that conflict with Git. Nothing was written. Pull again.";

/** GRU-FR-PLFW: what a pull run that failed on `pull_target_changed` states. */
export const PULL_TARGET_CHANGED_STATEMENT =
  "The worktree no longer holds the branch this pull was for. Nothing was written. Pull again.";

/** GRU-FR-DBUS: what each blocker of a merge run's apply or restart states. */
export const MERGE_BLOCKER_SENTENCES: Record<string, string> = {
  merge_dirty_side:
    "A working copy of the stream or of the base branch holds uncommitted changes, so the merge could not be applied.",
  merge_guard_held:
    "Another merge or update of the repository holds the repository, so the merge could not be applied.",
  merge_apply_failed: "The application could not write the merge result.",
  merge_restart_failed:
    "A branch moved, and the application could not restart the merge on its new commits.",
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

/** GRU-FR-NWEC: the publication choice, in words. */
export function publicationSentence(
  publication: GraduationMergePublication,
): string {
  return publication.kind === "commit"
    ? "The result is committed under the author's message."
    : "The result is left uncommitted in the base worktree.";
}

/** GRU-FR-UKNC / GRU-FR-NWEC / GRU-FR-PRNW: the provenance line of a merge run. */
export function mergeProvenanceLine(run: GraduationRun): string {
  const merge = run.merge!;
  if (merge.pull) {
    const worktree = run.directTarget?.worktreeName ?? merge.pull.worktreePath;
    if (merge.pull.source === "default_branch") {
      return `Updates the local branch “${merge.pull.branch}” from “${merge.pull.upstream}” in the worktree “${worktree}”.`;
    }
    return `Pulls “${merge.pull.upstream}” into the local branch “${merge.pull.branch}” in the worktree “${worktree}”.`;
  }
  return `Merges the work stream “${run.streamName}” (branch “${merge.streamBranch}”) into the base branch “${merge.baseBranch}”.`;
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
  // RTL-FR-BOGV: a pull run has no stream, so it names its upstream.
  const other = merge.pull?.upstream ?? "stream";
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
 * GRU-FR-JRMA: where the merge landed. Null before the run has a result, so a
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
  return `Merged into ${merge.baseBranch} and left as an uncommitted change in the base worktree.`;
}

/**
 * GRU-FR-QYEE / GRU-FR-QMWX: the one line a failed run states.
 *
 * A merge run whose merge could not restart states why, in words this surface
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
  if (run.merge && run.failure?.code === "merge_branch_moved") {
    return MERGE_BRANCH_GONE_STATEMENT;
  }
  if (run.merge && run.failure?.code === "unsupported_conflict") {
    return MERGE_NEEDS_GIT_STATEMENT;
  }
  return run.failure?.message ?? "The run failed.";
}
