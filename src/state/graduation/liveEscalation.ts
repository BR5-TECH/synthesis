/**
 * A tool-form escalation that a run holds while its turn still runs
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-TWVA,
 * GRU-FR-APOD; `../../../specifications/core/GXD-graduation-execution.md`
 * GXD-FR-QPXW, GXD-FR-SDJY).
 *
 * Pure: everything here is read from the run as the backend reports it, and
 * the time is an argument, so a test controls it.
 */

import type { GraduationRun } from "../../types/graduation";

const MS_PER_MINUTE = 60_000;

/**
 * GRU-FR-TWVA: whether a `working` or `reviewing` run holds an open tool-form
 * escalation. It stays open after its wait ends, until the author answers it
 * or the run comes to rest on it (GXD-FR-SDJY).
 */
export function holdsOpenToolEscalation(run: GraduationRun): boolean {
  return (
    (run.state === "working" || run.state === "reviewing") &&
    run.escalation?.route === "tool"
  );
}

/**
 * GXD-FR-QPXW: the instant at which the agent's wait ends, while the run holds
 * an open tool-form escalation that is live. Otherwise `null`.
 */
export function liveUntilOf(run: GraduationRun): string | null {
  if (!holdsOpenToolEscalation(run)) return null;
  return run.escalation?.liveUntil ?? null;
}

/**
 * GRU-FR-APOD / GEA-FR-EZLF / INB-FR-FBQS: the whole minutes left until
 * `until`, rounded up, so the last minute reads as "1 min left" and 0 means
 * that the wait ended. `null` where no instant is given or it cannot be read.
 */
export function minutesLeft(until: string | null | undefined, nowMs: number): number | null {
  if (!until) return null;
  const untilMs = Date.parse(until);
  if (Number.isNaN(untilMs)) return null;
  return Math.max(0, Math.ceil((untilMs - nowMs) / MS_PER_MINUTE));
}

/** GRU-FR-APOD: the words of a live wait. */
export const AGENT_WAITS_WORDS = "The agent waits for your answer";
/** GRU-FR-APOD: the words after the wait ended. */
export const AGENT_STOPS_WORDS = "The agent stops to wait for your answer";

/** GRU-FR-APOD / INB-FR-FBQS: "25 min left". */
export function minutesLeftWords(minutes: number): string {
  return `${minutes} min left`;
}

/**
 * GRU-FR-APOD: the state sentence of a run that holds an open tool-form
 * escalation, or `null` for any other run. While the wait is live it says that
 * the agent waits and the whole minutes left. After `live_until`, or where the
 * backend cleared it, it says that the agent stops to wait.
 */
export function toolEscalationSentence(run: GraduationRun, nowMs: number): string | null {
  if (!holdsOpenToolEscalation(run)) return null;
  const minutes = minutesLeft(liveUntilOf(run), nowMs);
  return minutes !== null && minutes > 0
    ? `${AGENT_WAITS_WORDS} · ${minutesLeftWords(minutes)}`
    : AGENT_STOPS_WORDS;
}
