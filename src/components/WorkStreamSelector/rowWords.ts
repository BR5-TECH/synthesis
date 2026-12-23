/**
 * What the badge and the facts line of a stream row say
 * (`../../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-SOAS,
 * WSS-FR-SJKS, WSS-FR-FUHC).
 */

import type { WorkStreamSummary } from "../../types";

/**
 * WSS-FR-SJKS: the branch without its first segment, which is the same for each
 * stream. The row carries the whole name in its tooltip and in its accessible
 * description.
 */
export function shortBranch(branch: string): string {
  const cut = branch.indexOf("/");
  return cut < 0 ? branch : `…${branch.slice(cut)}`;
}

/**
 * WSS-FR-FUHC: whether the listing could compare the stream with its base. The
 * backend sends zero counts and no tip where one of the two branches is gone.
 */
export function comparable(summary: WorkStreamSummary): boolean {
  return summary.baseTipRevision.length > 0;
}

/** WSS-FR-FUHC: how far the stream stands from its base, with no zero count. */
export function baseGapWords(summary: WorkStreamSummary): string {
  const { aheadOfBase: ahead, behindBase: behind } = summary;
  const base = summary.stream.baseBranch;
  if (!comparable(summary)) return `cannot be compared with ${base}`;
  if (ahead > 0 && behind > 0) return `${ahead} ahead, ${behind} behind ${base}`;
  if (ahead > 0) return `${ahead} ahead of ${base}`;
  if (behind > 0) return `${behind} behind ${base}`;
  return `up to date with ${base}`;
}

/**
 * WSS-FR-FUHC: how many runs wait on the stream. The backend counts each run
 * that is not terminal, so the run that holds the stream is in its count.
 */
export function waitingRunCount({ stream, queuedRunCount }: WorkStreamSummary): number {
  return Math.max(0, queuedRunCount - (stream.busyRunId ? 1 : 0));
}

/**
 * WSS-FR-SJKS: the one badge of a row. A row can be in more than one of these
 * states; the first in this order is the one that decides what the author can
 * do, and the lines under it say each of them.
 */
export function rowBadge(state: {
  missing: boolean;
  branchMissing: boolean;
  updating: boolean;
  held: boolean;
  /** The state of an update that waits on the author. */
  stopped: string | undefined;
}): { text: string; tone: "warn" | "accent" | "danger" } | null {
  if (state.missing) return { text: "Missing", tone: "warn" };
  if (state.updating) return { text: "Updating", tone: "accent" };
  if (state.held) return { text: "Busy", tone: "warn" };
  if (state.stopped === "escalated") return { text: "Asks you", tone: "warn" };
  if (state.stopped) return { text: "Update stopped", tone: "danger" };
  if (state.branchMissing) return { text: "Branch gone", tone: "warn" };
  return null;
}
