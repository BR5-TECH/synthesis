/** The operations of `DRF-drift-checks.md`. */
import type { DriftAnswerInput, DriftCheck, DriftChecks, DriftCheckSummary, DriftOutcome } from "../types";
import { invoke } from "./invoke";

/** DRF-FR-IPTN: the check of the parts that an earlier check did not finish. */
export const continueDriftCheck = (continues: string) =>
  invoke<DriftCheckSummary>("start_drift_check", { request: null, continues });

export const listDriftChecks = () => invoke<DriftChecks>("list_drift_checks");

export const readDriftCheck = (checkId: string) => invoke<DriftCheck>("read_drift_check", { checkId });

export const decideDrift = (checkId: string, answers: DriftAnswerInput[]) =>
  invoke<DriftOutcome[]>("decide_drift", { checkId, answers });

export const questionDrift = (checkId: string, id: string) => invoke<DriftCheck>("question_drift", { checkId, id });

/** The default agent writes a new text for a difference whose edit fits no more. */
export const rewriteDrift = (checkId: string, id: string) => invoke<unknown>("rewrite_drift", { checkId, id });

export const undoDrift = (checkId: string, ids: string[]) => invoke<DriftOutcome[]>("undo_drift", { checkId, ids });

export const planDriftWork = (checkId: string) => invoke<{ planned: number }>("plan_drift_work", { checkId });
