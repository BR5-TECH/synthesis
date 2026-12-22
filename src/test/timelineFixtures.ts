/**
 * What the tests of the run timeline share
 * (`../../specifications/ui/RTL-run-timeline.md`): milestone snapshots, findings
 * with their ledger entries, and pass records.
 */
import type { FindingRecord, ReviewFinding } from "../types/graduation";
import type { PassRecord } from "../types/graduationObservability";
import type { StepStatus, TurnItem, TurnMilestone, TurnSteps } from "../state/graduation";
import { makePass } from "./graduationFixtures";

export const SINCE = "2026-09-06T09:00:00Z";

/** One item, with the IDs that it addresses. */
export function item(title: string, status: StepStatus, ...addresses: string[]): TurnItem {
  return { title, status, sinceMs: Date.parse(SINCE), addresses };
}

/** One milestone, with its items. */
export function milestone(
  title: string,
  status: StepStatus,
  ...items: TurnItem[]
): TurnMilestone {
  return { title, status, sinceMs: Date.parse(SINCE), items };
}

/** The steps of a turn, as `stepsFromSnapshot` gives them. */
export function steps(
  milestones: TurnMilestone[],
  over: Partial<TurnSteps> = {},
): TurnSteps {
  return { revision: 1, planChange: null, now: null, ...over, milestones };
}

const at = (ms: number | null) => (ms === null ? null : new Date(ms).toISOString());

/** MLT-FR-QXAY: the same steps as one snapshot line. */
export function snapshotOf(held: TurnSteps): string {
  return JSON.stringify({
    event: "milestones",
    schema: 2,
    revision: held.revision,
    ...(held.planChange ? { plan_change: held.planChange } : {}),
    milestones: held.milestones.map((entry) => ({
      title: entry.title,
      status: entry.status,
      since: at(entry.sinceMs),
      items: entry.items.map((step) => ({
        title: step.title,
        status: step.status,
        since: at(step.sinceMs),
        addresses: step.addresses,
      })),
    })),
    now: held.now,
  });
}

/** One finding with its ID. */
export function finding(id: string, over: Partial<ReviewFinding> = {}): ReviewFinding {
  return {
    id,
    severity: "major",
    description: `Finding ${id}`,
    affectedFiles: ["src/a.ts"],
    correction: `Correct ${id}`,
    ...over,
  };
}

/** GXD-FR-MCKO: the ledger entry of a finding. Its pass is the one its ID names. */
export function entry(
  id: string,
  status: FindingRecord["status"] = "open",
  over: Partial<FindingRecord> = {},
): FindingRecord {
  return {
    pass: Number(id.slice(1).split(".")[0]),
    finding: finding(id),
    status,
    unresolvedCount: 0,
    note: null,
    ...over,
  };
}

/** The record of a pass that a review sent back, with what the review raised. */
export function revised(pass: number, ids: string[] = [], over: Partial<PassRecord> = {}): PassRecord {
  return makePass({
    pass,
    status: "failed",
    verdict: "revise",
    findings: ids.map((id) => finding(id)),
    startedAt: "2026-09-06T09:00:00Z",
    endedAt: "2026-09-06T09:12:00Z",
    ...over,
  });
}
