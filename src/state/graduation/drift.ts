/**
 * What a drift run says about itself
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-YREV).
 *
 * A drift run is a graduation run that carries `drift` data
 * (`../../../specifications/core/GRD-graduation.md` GRD-FR-VVZH). It does the
 * turns of one drift check. It has no task and no stream, and it changes no
 * file. Pure functions of a run as the backend reports it.
 */

import type { GraduationRun } from "../../types/graduation";
import type { ProgressStage } from "../runProgress";

/** GRD-FR-VVZH: a run is a drift run when its record carries `drift`. */
export function isDriftRun(run: GraduationRun): boolean {
  return Boolean(run.drift);
}

/**
 * GRD-FR-KAKU / GRD-FR-VVZH: a PR summary run or a drift run. It has no task and
 * no stream, makes no commit, and has no pass.
 */
export function isTasklessRun(run: GraduationRun): boolean {
  return Boolean(run.prSummary) || isDriftRun(run);
}

/** GRD-FR-VVZH: the queue of each drift run of the project. */
export const DRIFT_QUEUE_KEY = "drift";

/** GRU-FR-YREV: the three stages of a drift run. It never reaches the review. */
export const DRIFT_STAGES: ProgressStage[] = [
  {
    id: "queued",
    label: "Queued",
    description: "Waiting until no other run needs the slot",
  },
  {
    id: "working",
    label: "Comparing",
    description: "Comparing the HLD, the specifications, and the code",
  },
  {
    id: "done",
    label: "Done",
    description: "The check ended",
  },
];

/** GRU-FR-YREV: the place of a drift run in its check. */
export function driftPartWords(run: GraduationRun): string | null {
  const { part = 0, parts = 0 } = run.drift ?? {};
  return part > 0 && parts > 0 ? `part ${part} of ${parts}` : null;
}

/** GRU-FR-YREV: the condition line of a drift run that works. */
export function driftWorkingSentence(run: GraduationRun): string {
  const part = driftPartWords(run);
  return part === null ? "Comparing" : `Comparing · ${part}`;
}

export const DRIFT_PROVENANCE_LINE = "Compares the HLD, the specifications, and the code.";

/** What a drift run says when it ended. It changes no file in any state. */
export function driftOutcome(run: GraduationRun): string | null {
  switch (run.state) {
    case "completed":
      return "Compared the parts of the check. No file was changed.";
    case "discarded":
      return "Discarded. The differences that it found stay.";
    case "failed":
      return run.failure?.message ?? "The run failed.";
    default:
      return null;
  }
}
