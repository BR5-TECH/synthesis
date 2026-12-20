/**
 * The counts and the rows of the trace band (`HLE-hld-editor.md` HLE-FR-ZQZR,
 * HLE-FR-JAHM), and the surface that each row opens by the routing of
 * `WQU-work-queue.md` WQU-FR-KKBS.
 */
import { milestoneOf, type FactoryPlan } from "../../../state/factoryPlan";
import type { FactoryRoute } from "../../../state/factoryRoutes";
import type { FactoryState, HldGaps, HldTrace } from "../../../types";

export type TraceCount = "roadmap" | "change_requests" | "runs" | "merged" | "off_hld";

export const TRACE_COUNTS: readonly TraceCount[] = ["roadmap", "change_requests", "runs", "merged", "off_hld"];

/** One row of an expanded count. */
export interface TraceRow {
  key: string;
  milestone: string;
  label: string;
  status: string;
  route: FactoryRoute;
}

/** HLE-FR-ZQZR: the words of a count. */
export function countWords(kind: TraceCount, n: number): string {
  switch (kind) {
    case "roadmap":
      return `${n} roadmap ${n === 1 ? "item" : "items"}`;
    case "change_requests":
      return `${n} change ${n === 1 ? "request" : "requests"}`;
    case "runs":
      return `${n} ${n === 1 ? "run" : "runs"}`;
    case "merged":
      return `${n} merged`;
    case "off_hld":
      return `off-HLD ${n}`;
  }
}

/** A status of FOR in words. A null status, which the trace holds before FOR gives one, is empty. */
const statusWord = (status: string | null) => (status ?? "").replace(/_/g, " ");

/** WQU-FR-KKBS: the surface of one plan item, by its status. */
export function itemRoute(state: FactoryState | null, itemId: string): FactoryRoute {
  const item = state?.items.find((i) => i.itemId === itemId);
  const latestRun = item?.runs[item.runs.length - 1] ?? null;
  switch (item?.status) {
    case "awaiting_author":
      return { kind: "run", runId: latestRun, view: "question" };
    case "failed":
      return { kind: "run", runId: latestRun, view: "failure" };
    case "awaiting_merge":
      return { kind: "merge", itemId, runId: latestRun };
    case "running":
      return { kind: "run", runId: latestRun, view: "run" };
    default:
      // RMP-FR-VHAE: a feature in the plan opens in the full feature view.
      return item && item.kind !== "feature"
        ? { kind: "change_request", itemId }
        : { kind: "plan_feature", itemId };
  }
}

function names(plan: FactoryPlan | null, itemId: string): { milestone: string; label: string } {
  const milestoneId = plan ? milestoneOf(plan, itemId) : null;
  return {
    milestone: milestoneId ? (plan?.byId.get(milestoneId)?.name ?? milestoneId) : "",
    label: plan?.byId.get(itemId)?.name ?? itemId,
  };
}

/** The off-HLD items in the milestones of the items that cite the feature. */
function offHldOf(trace: HldTrace, gaps: HldGaps | null, plan: FactoryPlan | null): string[] {
  if (!gaps || !plan) return [];
  const milestones = new Set(trace.items.map((i) => milestoneOf(plan, i.itemId)));
  milestones.delete(null);
  return gaps.offHld.filter((id) => milestones.has(milestoneOf(plan, id)));
}

/** HLE-FR-ZQZR / HLE-FR-JAHM: the rows of each count. */
export function traceRows(
  trace: HldTrace,
  state: FactoryState | null,
  plan: FactoryPlan | null,
  gaps: HldGaps | null,
): Record<TraceCount, TraceRow[]> {
  const statusOf = (itemId: string) =>
    statusWord(state?.items.find((i) => i.itemId === itemId)?.status ?? trace.items.find((i) => i.itemId === itemId)?.status ?? null);
  return {
    roadmap: trace.items
      .filter((i) => i.kind === "feature")
      .map((i) => ({ key: i.itemId, ...names(plan, i.itemId), label: plan?.byId.get(i.itemId)?.name ?? i.name, status: statusWord(i.status ?? state?.items.find((s) => s.itemId === i.itemId)?.status ?? null), route: itemRoute(state, i.itemId) })),
    change_requests: trace.changeRequests.map((c) => ({
      key: c.itemId,
      ...names(plan, c.itemId),
      status: statusOf(c.itemId),
      route: { kind: "change_request", itemId: c.itemId },
    })),
    runs: trace.runs.map((r) => ({
      key: r.runId,
      ...names(plan, r.itemId),
      status: statusWord(r.state),
      route: { kind: "run", runId: r.runId, view: "run" },
    })),
    merged: trace.commits.map((c) => ({
      key: c.commit,
      ...names(plan, c.itemId),
      status: "merged",
      route: { kind: "plan_item", itemId: c.itemId },
    })),
    off_hld: offHldOf(trace, gaps, plan).map((itemId) => ({
      key: itemId,
      ...names(plan, itemId),
      status: statusOf(itemId),
      route: itemRoute(state, itemId),
    })),
  };
}
