/**
 * The queued runs a discard takes with it
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-CLFA,
 * GRU-FR-QYEE).
 *
 * Every function answers what the backend answers (GRD-FR-QCZF), so the
 * confirmation names the runs the operation will remove and no others.
 */

import type { GraduationQueue, GraduationRun } from "../../types/graduation";
import { isMergeRun, runTitle } from "./merge";
import { isDriftRun, isTasklessRun } from "./drift";
import { isPrSummaryRun } from "./prSummary";
import { holdsQueue, isAgentWork, runQueueKey } from "./runState";

/**
 * GRD-FR-BNTC: whether this run holds its queue, at rest or at work.
 *
 * GRD-FR-CCHK, GRD-FR-PUFC, GRD-FR-DWAQ: a `failed` PR summary run, merge run,
 * or drift run holds its queue no more.
 */
export function holdsItsQueue(run: GraduationRun): boolean {
  if (run.state === "failed" && (isTasklessRun(run) || run.merge)) return false;
  return holdsQueue(run.state) || (run.state === "queued" && Boolean(run.dispatched));
}

/**
 * GRD-FR-QCZF: the runs queued behind this run in its own queue, in the
 * project's run order. A run that does not hold its queue takes none with it, and
 * a run ahead of it stays. A drift run takes no other check with it.
 */
export function runsRemovedByDiscard(
  queue: GraduationQueue | null | undefined,
  run: GraduationRun,
): GraduationRun[] {
  if (!queue || isDriftRun(run) || !holdsItsQueue(run)) return [];
  const position = queue.runs.findIndex((entry) => entry.id === run.id);
  if (position === -1) return [];
  const key = runQueueKey(run);
  return queue.runs
    .slice(position + 1)
    .filter(
      (entry) =>
        runQueueKey(entry) === key && entry.state === "queued" && !holdsItsQueue(entry),
    );
}

/** GRU-FR-CLFA: what a discard ends, in the words of its confirmation. */
export function discardStatement(run: GraduationRun): string {
  if (run.state === "queued") return "The run does not start.";
  if (isPrSummaryRun(run)) return "The run ends with no result.";
  if (isDriftRun(run)) return "The check ends. The differences that it found stay.";
  if (isMergeRun(run)) return "The run ends, and its branch stays as it is.";
  const ends = isAgentWork(run.state)
    ? "The turn that works now stops, and the run cannot continue."
    : "The run cannot continue.";
  return `${ends} Its commits stay on the branch. Work that is not committed stays in the working copy.`;
}

/** GRU-FR-CLFA: what the confirmation states about the runs it removes. */
export function removalStatement(removed: GraduationRun[]): string {
  const names = removed.map((entry) => `“${runTitle(entry)}”`).join(", ");
  const noun = removed.length === 1 ? "run" : "runs";
  return (
    `This also removes the ${noun} queued behind it: ${names}. ` +
    "Their tasks are active again and are not implemented."
  );
}

/** GRU-FR-QYEE: what a failed run says about the runs queued behind it. */
export const FAILED_HOLD_STATEMENT =
  "The runs queued behind it stay queued until you discard it. Discarding it removes them.";
