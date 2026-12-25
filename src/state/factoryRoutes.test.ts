/**
 * The route function of the Factory surfaces (`FRG-factory-region.md`
 * FRG-FR-SMQR, `INB-decision-inbox.md` INB-FR-MMGR, INB-FR-LFYP,
 * `WQU-work-queue.md` WQU-FR-KKBS). Until the later surfaces exist, each route
 * opens the nearest surface that does.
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
  it("FRG-FR-SMQR, INB-FR-LFYP: an HLD file opens in the Editor by its path", () => {
    go({ kind: "hld_file", path: "docs/HLD.md", gapFilter: true });
    expect(targets.openFile).toHaveBeenCalledWith("docs/HLD.md");
  });

  it("INB-FR-MMGR: a run question, a failure, and a cost gate open the run; with no run, the Runs panel", () => {
    go({ kind: "run", runId: "r1", view: "question" });
    go({ kind: "run", runId: "r2", view: "failure" });
    go({ kind: "run", runId: null, view: "cost_gate" });
    expect(targets.openRun.mock.calls).toEqual([["r1"], ["r2"]]);
    expect(targets.openRuns).toHaveBeenCalledTimes(1);
  });

  it("FRG-FR-SMQR: In runs opens the Runs panel", () => {
    go({ kind: "runs_panel" });
    expect(targets.openRuns).toHaveBeenCalledTimes(1);
  });

  it("INB-FR-LFYP, WQU-FR-KKBS: a merge opens its run, or the plan item where it has no run", () => {
    go({ kind: "merge", itemId: "t1", runId: "r1" });
    go({ kind: "merge", itemId: "t2", runId: null });
    expect(targets.openRun).toHaveBeenCalledWith("r1");
    expect(targets.showPlanItem).toHaveBeenCalledWith("t2");
  });

  it("INB-FR-MMGR, INB-FR-LFYP: features, change requests, and a batch start open their plan item in the Map", () => {
    go({ kind: "roadmap_proposal", itemId: "m1" });
    go({ kind: "change_request", itemId: "t3" });
    go({ kind: "batch_decision", itemId: null, itemIds: ["t8"] });
    go({ kind: "plan_item", itemId: "m2" });
    expect(targets.showPlanItem.mock.calls).toEqual([["m1"], ["t3"], ["t8"], ["m2"]]);
  });

  it("INB-FR-MMGR: a go opens the Go window with its scope, or its plan item where the host has no window", () => {
    const scope = { kind: "feature", itemId: "f1" } as const;
    const openGo = vi.fn();
    routeFactory({ kind: "go", scope, name: "Card capture" }, { ...targets, openGo } as unknown as FactoryRouteTargets);
    expect(openGo).toHaveBeenCalledWith(scope, "Card capture");
    go({ kind: "go", scope, name: "Card capture" });
    expect(targets.showPlanItem.mock.calls).toEqual([["f1"]]);
  });

  it("FRG-FR-SMQR, INB-FR-LFYP: the Reconcile tab and a queue proposal open the Map on its Delivery lens", () => {
    go({ kind: "reconcile" });
    go({ kind: "queue_proposal", proposalId: "p1" });
    expect(targets.showPlanItem.mock.calls).toEqual([[null], [null]]);
  });

  it("HLE-FR-ESMW, RMP-FR-HRGM: with the Factory routes, an HLD file takes the Gaps filter and a milestone opens the roadmap proposal", () => {
    const openHldFile = vi.fn();
    const openRoadmap = vi.fn();
    const full = { ...targets, openHldFile, openRoadmap } as unknown as FactoryRouteTargets;
    routeFactory({ kind: "hld_file", path: "docs/HLD.md", gapFilter: true }, full);
    routeFactory({ kind: "hld_file", path: "docs/HLD.md" }, full);
    routeFactory({ kind: "roadmap_proposal", itemId: "m1" }, full);
    expect(openHldFile.mock.calls).toEqual([["docs/HLD.md", true], ["docs/HLD.md", false]]);
    expect(openRoadmap).toHaveBeenCalledWith("m1");
    expect(targets.openFile).not.toHaveBeenCalled();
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

  it("INB-FR-XMNU: a run route that names an entry gives it to the run tab; with no run tab, the run opens in the Runs panel", () => {
    const openRunTab = vi.fn();
    const full = { ...targets, openRunTab } as unknown as FactoryRouteTargets;
    routeFactory({ kind: "run", runId: "r1", view: "run", entry: "note:n1" }, full);
    routeFactory({ kind: "run", runId: "r1", view: "run" }, full);
    expect(openRunTab.mock.calls).toEqual([["r1", "run", "note:n1"], ["r1", "run"]]);
    go({ kind: "run", runId: "r2", view: "run", entry: "follow_up:f1" });
    expect(targets.openRun).toHaveBeenCalledWith("r2");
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

  it("MGD-FR-WNWC, FRG-FR-SMQR, RCT-FR-TOFZ, INB-FR-LFYP: a merge opens the merge tab, Merged opens the Reconcile tab, and a queue proposal focuses its card", () => {
    const openMerge = vi.fn();
    const openReconcile = vi.fn();
    const focusQueueProposal = vi.fn();
    const full = { ...targets, openMerge, openReconcile, focusQueueProposal } as unknown as FactoryRouteTargets;
    routeFactory({ kind: "merge", itemId: "t1", runId: "r1" }, full);
    routeFactory({ kind: "reconcile" }, full);
    routeFactory({ kind: "queue_proposal", proposalId: "qp1" }, full);
    expect(openMerge).toHaveBeenCalledWith("t1");
    expect(openReconcile).toHaveBeenCalledTimes(1);
    expect(focusQueueProposal).toHaveBeenCalledWith("qp1");
    expect(targets.openRun).not.toHaveBeenCalled();
    expect(targets.showPlanItem).not.toHaveBeenCalled();
  });
});
