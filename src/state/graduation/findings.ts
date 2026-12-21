/**
 * Where each finding and each conflict of a run stands
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-PVJR, RTL-FR-FZZP,
 * RTL-FR-GHQZ, RTL-FR-XUCR).
 *
 * Pure functions of a run and of the steps of its work turn. The status of a
 * finding is the backend's (GRL-FR-ADGD). What an open one shows between two
 * reviews is read from the steps, which are the agent's own account.
 */

import type { FindingStatus, GraduationRun, ReviewFinding } from "../../types/graduation";
import { hasReadableProgress } from "../../types/graduationObservability";
import type { TurnSteps } from "./snapshot";

/** One finding of a run, as the timeline and the ledger show it. */
export interface RunFinding {
  id: string;
  /** The pass of the review that raised it. */
  pass: number;
  finding: ReviewFinding;
  /** RTL-FR-GHQZ: null where the run was recorded with no findings ledger. */
  status: FindingStatus | null;
  unresolvedCount: number;
  note: string | null;
}

/** RTL-FR-KNAT, RTL-FR-GHQZ: every finding of a run, in ID order. */
export function runFindings(run: GraduationRun): RunFinding[] {
  const ledger = run.checkpoint?.findings ?? [];
  if (ledger.length > 0) {
    return ledger.map((record) => ({
      id: record.finding.id ?? "",
      pass: record.pass,
      finding: record.finding,
      status: record.status,
      unresolvedCount: record.unresolvedCount ?? 0,
      note: record.note ?? null,
    }));
  }
  if (!hasReadableProgress(run.observability)) return [];
  // A pass that has two records shows the later one, as the timeline does.
  const records = new Map((run.observability?.passes ?? []).map((held) => [held.pass, held]));
  return [...records.values()].flatMap((record) =>
    record.findings.map((finding, at) => ({
      id: finding.id ?? `R${record.pass}.${at + 1}`,
      pass: record.pass,
      finding,
      status: null,
      unresolvedCount: 0,
      note: null,
    })),
  );
}

/** RTL-FR-PVJR: what a row of the findings ledger shows. */
export type FindingState = "verified" | "advisory" | "fixed" | "fixing" | "in_plan" | "open";

/** RTL-FR-KNAT: the states in the order of the bar and of the count line. */
export const FINDING_STATES: readonly FindingState[] = [
  "verified",
  "advisory",
  "fixed",
  "fixing",
  "in_plan",
  "open",
];

/** RTL-FR-PVJR: a state in words. */
export function findingStateLabel(state: FindingState): string {
  return state === "in_plan" ? "in plan" : state;
}

/** The steps that speak for a run's open findings, and whether their turn works. */
export interface SpeakingSteps {
  steps: TurnSteps | null;
  live: boolean;
}

/** RTL-FR-FZZP: what the steps say of one ID. A skipped item says nothing. */
function plannedState(
  id: string,
  { steps, live }: SpeakingSteps,
): "fixing" | "fixed" | "in_plan" | null {
  const items = (steps?.milestones ?? [])
    .flatMap((milestone) => milestone.items)
    .filter((item) => item.status !== "skipped" && item.addresses.includes(id));
  if (items.length === 0) return null;
  if (live && items.some((item) => item.status === "in_progress")) return "fixing";
  return items.every((item) => item.status === "done") ? "fixed" : "in_plan";
}

/** RTL-FR-PVJR, RTL-FR-FZZP, RTL-FR-GHQZ: the state of one finding, or null. */
export function findingState(finding: RunFinding, speaking: SpeakingSteps): FindingState | null {
  switch (finding.status) {
    case null:
      return null;
    case "resolved":
      return "verified";
    case "advisory":
      return "advisory";
    case "open":
      return plannedState(finding.id, speaking) ?? "open";
  }
}

/** RTL-FR-KNAT: how many findings stand in each state, without the empty ones. */
export function countFindingStates(
  states: ReadonlyArray<FindingState | null>,
): Array<{ state: FindingState; count: number }> {
  return FINDING_STATES.map((state) => ({
    state,
    count: states.filter((held) => held === state).length,
  })).filter((entry) => entry.count > 0);
}

/** RTL-FR-CSZH: `1 critical, 2 major`, or an empty string. */
export function severityCounts(findings: readonly ReviewFinding[]): string {
  return (["critical", "major", "minor"] as const)
    .map((severity) => ({
      severity,
      count: findings.filter((finding) => finding.severity === severity).length,
    }))
    .filter((entry) => entry.count > 0)
    .map((entry) => `${entry.count} ${entry.severity}`)
    .join(", ");
}

/** RTL-FR-XUCR: what a row of the conflicts ledger shows. */
export type ConflictState = "unresolved" | "in_plan" | "settling" | "settled" | "reviewed";

/** One path that Git could not merge. */
export interface RunConflict {
  /** GRL-FR-TDYL: `C<n>`, by its place among the run's conflicts. */
  id: string;
  path: string;
  /** RTL-FR-XUCR: null where nothing is known of it. */
  state: ConflictState | null;
}

/** RTL-FR-XUCR: a state in words. */
export function conflictStateLabel(state: ConflictState): string {
  return state === "in_plan" ? "in plan" : state;
}

/**
 * RTL-FR-BOGV, RTL-FR-XUCR: the conflicts of a merge run. `reviewed` is whether
 * a review found the merge ready. A null `pass` is one that is not known.
 */
export function runConflicts(
  run: GraduationRun,
  pass: number | null,
  speaking: SpeakingSteps,
  reviewed: boolean,
): RunConflict[] {
  return (run.merge?.conflicts ?? []).map((conflict, at) => {
    const id = `C${at + 1}`;
    const planned = plannedState(id, speaking);
    const state: ConflictState | null = reviewed
      ? "reviewed"
      : planned === "fixing"
        ? "settling"
        : planned === "fixed"
          ? "settled"
          : (planned ?? (pass === 1 ? "unresolved" : null));
    return { id, path: conflict.path, state };
  });
}
