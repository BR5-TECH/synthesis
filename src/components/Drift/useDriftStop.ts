/**
 * Why a check stopped before its end, and how it goes on (`DCC-decision-cards.md`
 * DCC-FR-NWSK). The run of the check says it, so the run queue is read once.
 */
import { listGraduationQueue } from "../../api";
import { actionsFor, interruptionCause } from "../../state/graduation";
import type { DriftCheck, GraduationQueue, GraduationRun } from "../../types";
import { useFactoryLoad } from "../Factory/useFactoryLoad";

export interface DriftStop {
  /** One sentence. */
  words: string;
  /** **Continue** goes on in the same check. Null where the run ended for ever. */
  runId: string | null;
}

/** The sentence of a stop, from the run that did the check. A run that is gone was discarded. */
export function stopWords(state: "stopped" | "failed", run: GraduationRun | undefined): string {
  if (state === "failed") return ["The check failed.", run?.failure?.message].filter(Boolean).join(" ");
  const reason = run?.state === "interrupted" ? run.interruption?.reason : undefined;
  return reason ? `The check stopped, because ${interruptionCause(reason)}.` : "The check was stopped.";
}

/** Null for a check that goes on or that reached its end. Undefined until the queue says if the run can go on. */
export function useDriftStop(check: DriftCheck | null): DriftStop | null | undefined {
  const { state = "ended", runId = null } = check?.summary ?? {};
  const isStopped = state === "stopped" || state === "failed";
  const { data, error } = useFactoryLoad<GraduationQueue>("drift_run", listGraduationQueue, { enabled: isStopped && runId !== null, key: runId ?? "", events: ["run"] });
  if (!isStopped) return null;
  if (runId !== null && data === null && error === null) return undefined;
  const run = data?.runs.find((r) => r.id === runId);
  return { words: stopWords(state, run), runId: run && actionsFor(run).includes("continue") ? run.id : null };
}
