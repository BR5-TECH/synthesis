/**
 * The route function of the Factory surfaces (`WQU-work-queue.md` WQU-FR-KKBS).
 * Where a host gives no target for a place, a route opens the nearest surface
 * that does.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

import { routeFactory, type FactoryRoute, type FactoryRouteTargets } from "./factoryRoutes";

let targets: { [K in keyof FactoryRouteTargets]: ReturnType<typeof vi.fn> };

beforeEach(() => {
  targets = { openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
});

const go = (route: FactoryRoute) => routeFactory(route, targets as unknown as FactoryRouteTargets);

describe("routeFactory", () => {
  it("WQU-FR-KKBS: a run opens in the Runs panel where the host has no run tab; with no run, the panel alone", () => {
    go({ kind: "run", runId: "r1", view: "question" });
    go({ kind: "run", runId: "r2", view: "failure" });
    go({ kind: "run", runId: null, view: "cost_gate" });
    expect(targets.openRun.mock.calls).toEqual([["r1"], ["r2"]]);
    expect(targets.openRuns).toHaveBeenCalledTimes(1);
  });

  it("WQU-FR-KKBS: a merge opens its run, or the plan item where it has no run", () => {
    go({ kind: "merge", itemId: "t1", runId: "r1" });
    go({ kind: "merge", itemId: "t2", runId: null });
    expect(targets.openRun).toHaveBeenCalledWith("r1");
    expect(targets.showPlanItem).toHaveBeenCalledWith("t2");
  });

  it("MDL-FR-JIKK: a plan item opens in the Map, and so do features, change requests, and a batch start where the host has no surface for them", () => {
    go({ kind: "roadmap_proposal", itemId: "m1" });
    go({ kind: "change_request", itemId: "t3" });
    go({ kind: "batch_decision", itemId: null, itemIds: ["t8"] });
    go({ kind: "plan_item", itemId: "m2" });
    expect(targets.showPlanItem.mock.calls).toEqual([["m1"], ["t3"], ["t8"], ["m2"]]);
  });

  it("RMP-FR-HRGM: with the Factory routes, a milestone opens the roadmap proposal", () => {
    const openRoadmap = vi.fn();
    routeFactory({ kind: "roadmap_proposal", itemId: "m1" }, { ...targets, openRoadmap } as unknown as FactoryRouteTargets);
    expect(openRoadmap).toHaveBeenCalledWith("m1");
    expect(targets.showPlanItem).not.toHaveBeenCalled();
  });

  it("CRA-FR-TSGD, FRT-FR-RMCU, BTD-FR-ZBAB: with the Factory tab routes, a change request, a run, and a batch open their surfaces", () => {
    const openChangeRequest = vi.fn();
    const openRunTab = vi.fn();
    const openBatch = vi.fn();
    const full = { ...targets, openChangeRequest, openRunTab, openBatch } as unknown as FactoryRouteTargets;
    routeFactory({ kind: "change_request", itemId: "t3" }, full);
    routeFactory({ kind: "run", runId: "r1", view: "failure" }, full);
    routeFactory({ kind: "run", runId: null, view: "cost_gate" }, full);
    routeFactory({ kind: "batch_decision", itemId: "m2", itemIds: ["t8", "t9"] }, full);
    routeFactory({ kind: "batch_decision", itemId: "m2", itemIds: [] }, full);
    expect(openChangeRequest).toHaveBeenCalledWith("t3");
    expect(openRunTab).toHaveBeenCalledWith("r1", "failure");
    expect(targets.openRuns).toHaveBeenCalledTimes(1);
    expect(openBatch).toHaveBeenCalledWith(["t8", "t9"]);
    expect(targets.showPlanItem).toHaveBeenCalledWith("m2");
    expect(targets.openRun).not.toHaveBeenCalled();
  });

  it("WQU-FR-HFMJ: the add flow keeps the chosen kind; with no add target, the Map shows the milestone", () => {
    const addPlanItem = vi.fn();
    go({ kind: "plan_add", milestoneId: "m1", itemKind: "defect" });
    expect(targets.showPlanItem).toHaveBeenCalledWith("m1");
    routeFactory({ kind: "plan_add", milestoneId: "m1", itemKind: "feature" }, { ...targets, addPlanItem } as unknown as FactoryRouteTargets);
    routeFactory({ kind: "plan_add", milestoneId: null, itemKind: "task" }, { ...targets, addPlanItem } as unknown as FactoryRouteTargets);
    expect(addPlanItem.mock.calls).toEqual([["m1", "feature"], [null, "task"]]);
    expect(targets.showPlanItem).toHaveBeenCalledTimes(1);
  });

  it("RMP-FR-VHAE: a feature in the plan opens the full feature view, or its plan item where the host has no feature view", () => {
    const openPlanFeature = vi.fn();
    go({ kind: "plan_feature", itemId: "f1" });
    expect(targets.showPlanItem).toHaveBeenCalledWith("f1");
    routeFactory({ kind: "plan_feature", itemId: "f2" }, { ...targets, openPlanFeature } as unknown as FactoryRouteTargets);
    expect(openPlanFeature).toHaveBeenCalledWith("f2");
    expect(targets.showPlanItem).toHaveBeenCalledTimes(1);
  });

  it("MGD-FR-WNWC: with the Factory routes, a merge opens the merge tab", () => {
    const openMerge = vi.fn();
    routeFactory({ kind: "merge", itemId: "t1", runId: "r1" }, { ...targets, openMerge } as unknown as FactoryRouteTargets);
    expect(openMerge).toHaveBeenCalledWith("t1");
    expect(targets.openRun).not.toHaveBeenCalled();
    expect(targets.showPlanItem).not.toHaveBeenCalled();
  });
});
