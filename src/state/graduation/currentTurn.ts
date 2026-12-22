/**
 * The turn whose steps and progress a run shows, and its times in words
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-TBNE,
 * GRU-FR-RVEQ, GRU-FR-SXAC, GRU-FR-FHLE; `../../../specifications/ui/RTL-run-timeline.md`
 * RTL-FR-QHCK).
 */

import type { GraduationRun } from "../../types";

/** GRU-FR-TBNE: the phase, as the log names it, and the pass of one turn. */
export interface TurnRef {
  phaseId: "working" | "review";
  pass: number;
}

/** RTL-FR-OWMG: the kind of a milestone snapshot. */
export const MILESTONE_KIND = "milestone";

/** GRU-FR-YMMF: the kind of the agent's own progress text. */
export const MESSAGE_KIND = "message";

/**
 * RSG-FR-WBCO: the kind of a step of the git branch exchange. The progress
 * line reads it with `message`, so the newer of the two is the line.
 */
export const EXCHANGE_KIND = "exchange";

/**
 * GRU-FR-TBNE: the turn that a run shows, or null where the run has
 * dispatched no turn.
 *
 * A run in `working` or `reviewing` is on the pass its checkpoint holds
 * (GRU-FR-PNVX). Any other run shows the last turn it dispatched, which is the
 * last segment of its activity index that names one of the two phases with a
 * pass number.
 */
export function currentTurnOf(run: GraduationRun): TurnRef | null {
  if (run.state === "working" || run.state === "reviewing") {
    const pass = run.checkpoint?.pass ?? 0;
    return pass >= 1 ? { phaseId: run.state === "working" ? "working" : "review", pass } : null;
  }
  const segments = run.logs?.activity?.segments ?? [];
  for (let at = segments.length - 1; at >= 0; at -= 1) {
    const segment = segments[at];
    if (
      (segment.phaseId === "working" || segment.phaseId === "review") &&
      segment.pass !== null &&
      segment.pass >= 1
    ) {
      return { phaseId: segment.phaseId, pass: segment.pass };
    }
  }
  return null;
}

/** GRU-FR-FHLE: a run in any state but `working` or `reviewing` has ended its turn. */
export function turnHasEnded(run: GraduationRun): boolean {
  return run.state !== "working" && run.state !== "reviewing";
}

/**
 * RTL-FR-QHCK, RTL-FR-NTFC: a span of time in words, in whole minutes, with
 * "under 1 min" below one minute.
 */
export function minutesLabel(fromMs: number, toMs: number): string {
  const minutes = Math.floor(Math.max(0, toMs - fromMs) / 60_000);
  if (minutes < 1) return "under 1 min";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}

