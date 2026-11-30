/**
 * The harness of the tests of the review of a plan proposal: a backend mocked
 * at `invoke`, the event bus, and a render of the summary row with the sheet
 * layer under one review store. The test files mock `@tauri-apps/api/core`,
 * `@tauri-apps/api/event`, and `../../logging`, and pass their mocks in.
 */
import { act, render, screen } from "@testing-library/react";
import type { Mock } from "vitest";

import { otherCommand } from "./invokeMocks";
import { MapPlanReviewStore } from "../state/mapPlan/reviewStore";
import type { GithubPlanIssueRead, MapPlanProposal, PlanCatalog } from "../types";
import { MapPlanContext, MapPlanEntry, MapPlanReviewLayer, type MapPlanHost } from "../components/MapPlanProposal";

export type Listeners = Map<string, Set<(e: { payload: unknown }) => void>>;

export interface Backend {
  proposal: MapPlanProposal;
  calls: { cmd: string; args: Record<string, unknown> }[];
  accept?: (args: { rowKey: string; edits?: unknown }) => Promise<MapPlanProposal>;
  /** MPR-FR-CTLG: the lists of the pickers. */
  catalog?: PlanCatalog;
  /** The read of a plan issue for the values that the issue has now. */
  issue?: (number: number) => Promise<GithubPlanIssueRead>;
  reject?: (args: { rowKey: string }) => Promise<MapPlanProposal>;
  reopen?: (args: { rowKey: string }) => Promise<MapPlanProposal>;
  retry?: (args: { rowKey: string }) => Promise<MapPlanProposal>;
  reprepare?: () => Promise<MapPlanProposal>;
}

export function wire(invokeMock: Mock, b: Backend) {
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    b.calls.push({ cmd, args });
    switch (cmd) {
      case "list_map_plan_proposals":
        return Promise.resolve([b.proposal]);
      case "accept_map_plan_row":
        return b.accept ? b.accept(args as { rowKey: string; edits?: unknown }) : Promise.resolve(b.proposal);
      case "read_map_plan_catalog":
        return b.catalog ? Promise.resolve(b.catalog) : Promise.reject({ code: "not_github_source", message: "no source" });
      case "read_github_plan_issue":
        return b.issue ? b.issue((args as { number: number }).number) : Promise.reject(new Error("no issue read"));
      case "reject_map_plan_row":
        return b.reject ? b.reject(args as { rowKey: string }) : Promise.resolve(b.proposal);
      case "reopen_map_plan_row":
        return b.reopen ? b.reopen(args as { rowKey: string }) : Promise.resolve(b.proposal);
      case "retry_map_plan_row":
        return b.retry ? b.retry(args as { rowKey: string }) : Promise.resolve(b.proposal);
      case "request_map_plan_reprepare":
        return b.reprepare ? b.reprepare() : Promise.resolve(b.proposal);
      case "open_tracker_link":
        return Promise.resolve();
      default:
        return otherCommand(cmd);
    }
  });
}

export function backend(invokeMock: Mock, p: MapPlanProposal): Backend {
  const b: Backend = { proposal: p, calls: [] };
  wire(invokeMock, b);
  return b;
}

export const callsOf = (b: Backend, cmd: string) => b.calls.filter((c) => c.cmd === cmd).map((c) => c.args);

export function fakeHost(over: Partial<MapPlanHost> = {}): MapPlanHost {
  return {
    itemOnCanvas: () => true,
    selectItem: () => {},
    openDraft: () => {},
    discuss: () => {},
    showDelivery: () => {},
    repository: "acme/app",
    kindOfIssue: () => "feature",
    kindOfType: (type) => (type ? "feature" : null),
    ...over,
  };
}

/** Render the summary row and the sheet layer, and wait for the row. */
export async function renderReview(
  b: Backend,
  options: { host?: MapPlanHost | null; proposer?: string } = {},
) {
  const store = new MapPlanReviewStore();
  const host = options.host === undefined ? fakeHost() : options.host;
  const view = render(
    <MapPlanContext.Provider value={{ store, host }}>
      <MapPlanEntry discussionId="t1" proposalId={b.proposal.id} proposer={options.proposer ?? "arch"} />
      <div data-testid="canvas-area">
        <MapPlanReviewLayer />
      </div>
    </MapPlanContext.Provider>,
  );
  await screen.findByTestId("map-plan-entry");
  return { store, view };
}

export function emit(listeners: Listeners, event: string, payload: unknown) {
  act(() => {
    for (const cb of listeners.get(event) ?? []) cb({ payload });
  });
}

/** MPR-FR-CTLG: a catalog with a few milestones, Types, Status options, labels, and plan issues. */
export const CATALOG: PlanCatalog = {
  milestones: [
    { number: 1, title: "M1", state: "open" },
    { number: 2, title: "M2", state: "open" },
  ],
  types: ["Feature", "Bug"],
  statuses: ["Backlog", "In progress", "Done"],
  labels: ["bug", "docs", "mcp", "draft"],
  issues: [
    { number: 11, title: "Ontological SQL validation" },
    { number: 18, title: "Model serving integration" },
  ],
};
