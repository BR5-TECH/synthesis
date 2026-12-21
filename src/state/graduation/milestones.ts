/**
 * The milestone list of a run's current turn
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-WQHM,
 * GRU-FR-TBNE, GRU-FR-CYDK, GRU-FR-PZGA, GRU-FR-PCRJ, GRU-FR-VZTD).
 *
 * Pure functions of a run and of the newest `milestone` record of its turn.
 * The executor wrote that record's summary as one milestone snapshot: the
 * whole list the agent last gave through the milestone tool
 * (`../../../specifications/tools/MLT-milestone-tool.md` MLT-FR-QXAY). A
 * milestone is a description for the author and decides nothing about a run.
 */

import type { GraduationRun } from "../../types";

/** GRU-FR-CYDK: the five states one milestone shows. */
export type MilestoneState = "pending" | "active" | "done" | "skipped" | "unknown";

/** One milestone of the snapshot, with the state it shows. */
export interface Milestone {
  title: string;
  state: MilestoneState;
  /** MLT-FR-WKVE: when the milestone got its status, in epoch milliseconds. */
  sinceMs: number | null;
}

/** GRU-FR-PZGA: the list one snapshot gives. */
export interface MilestoneView {
  milestones: Milestone[];
  /** GRU-FR-NPQY: what the agent said it does, or null. */
  now: string | null;
}

/** GRU-FR-TBNE: the phase and the pass of the turn a run's list shows. */
export interface CurrentTurn {
  phaseId: "working" | "reviewing";
  pass: number;
}

/** GRU-FR-JHVX: the one kind the list reads. */
export const MILESTONE_KIND = "milestone";

/** GRU-FR-YMMF: the kind of the agent's own progress text. */
export const MESSAGE_KIND = "message";

/**
 * RSG-FR-WBCO: the kind of a step of the git branch exchange. The progress
 * line reads it with `message`, so the newer of the two is the line.
 */
export const EXCHANGE_KIND = "exchange";

/**
 * GRU-FR-TBNE: the turn whose milestones a run shows, or null where the run has
 * dispatched no turn.
 *
 * A run in `working` or `reviewing` is on the pass its checkpoint holds
 * (GRU-FR-PNVX). Any other run shows the last turn it dispatched, which is the
 * last segment of its activity index that names one of the two phases with a
 * pass number.
 */
export function currentTurnOf(run: GraduationRun): CurrentTurn | null {
  if (run.state === "working" || run.state === "reviewing") {
    const pass = run.checkpoint?.pass ?? 0;
    return pass >= 1 ? { phaseId: run.state, pass } : null;
  }
  const segments = run.logs?.activity?.segments ?? [];
  for (let at = segments.length - 1; at >= 0; at -= 1) {
    const segment = segments[at];
    if (
      (segment.phaseId === "working" || segment.phaseId === "reviewing") &&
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

const STATUSES = ["pending", "in_progress", "done", "skipped"] as const;
type Status = (typeof STATUSES)[number];

/**
 * GRU-FR-PZGA, GRU-FR-ELDK, GRU-FR-CYDK, GRU-FR-FHLE, GRU-FR-NKDU: the list one
 * snapshot gives, or null where the summary is no snapshot or holds no
 * milestone. When `ended` is true, each milestone that is neither done nor
 * skipped is unknown.
 */
export function milestonesFromSnapshot(summary: string, ended: boolean): MilestoneView | null {
  let value: unknown;
  try {
    value = JSON.parse(summary);
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  if (record.event !== "milestones" || !Array.isArray(record.milestones)) return null;
  const milestones: Milestone[] = [];
  for (const item of record.milestones as unknown[]) {
    if (typeof item !== "object" || item === null) return null;
    const { title, status, since } = item as Record<string, unknown>;
    if (typeof title !== "string" || title.trim() === "") return null;
    if (!(STATUSES as readonly unknown[]).includes(status)) return null;
    const parsed = typeof since === "string" ? Date.parse(since) : Number.NaN;
    milestones.push({
      title,
      state: stateOf(status as Status, ended),
      sinceMs: Number.isNaN(parsed) ? null : parsed,
    });
  }
  if (milestones.length === 0) return null;
  const now = typeof record.now === "string" && record.now.trim() !== "" ? record.now : null;
  return { milestones, now };
}

function stateOf(status: Status, ended: boolean): MilestoneState {
  if (status === "done") return "done";
  if (status === "skipped") return "skipped";
  if (ended) return "unknown";
  return status === "in_progress" ? "active" : "pending";
}

/** GRU-FR-NPQY: the `now` line of a snapshot, or null. */
export function nowOfSnapshot(summary: string): string | null {
  return milestonesFromSnapshot(summary, false)?.now ?? null;
}

/**
 * GRU-FR-PCRJ, GRU-FR-VZTD: a span of time in words, in whole minutes, with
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

/** GRU-FR-PAQZ: the longest list that shows every milestone without a fold. */
export const FOLD_ABOVE = 8;

/**
 * GRU-FR-PAQZ: how many milestones at the start of a long list fold into one
 * row: the done and skipped ones before the first that is neither. Zero for a
 * list of 8 or fewer.
 */
export function foldedCount(milestones: readonly Milestone[]): number {
  if (milestones.length <= FOLD_ABOVE) return 0;
  let at = 0;
  while (
    at < milestones.length &&
    (milestones[at].state === "done" || milestones[at].state === "skipped")
  ) {
    at += 1;
  }
  return at;
}

/** GRU-FR-CYDK: the state in words, for the row and its accessible name. */
export function milestoneStateLabel(state: MilestoneState): string {
  switch (state) {
    case "pending":
      return "Pending";
    case "active":
      return "Active";
    case "done":
      return "Done";
    case "skipped":
      return "Skipped";
    case "unknown":
      return "Unknown";
  }
}
