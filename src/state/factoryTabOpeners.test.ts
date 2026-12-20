/**
 * The openers of the change request tab, the run tab, and the batch decision
 * (`CRA-change-request-approval.md` CRA-FR-TSGD, `FRT-factory-run-tab.md`
 * FRT-FR-RMCU, `BTD-batch-decision.md` BTD-FR-ZBAB).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { resetLogBufferForTest } from "../logging";
import { PLAN_DOC } from "../test/factoryFixtures";
import { batchDecisionRequest, closeBatchDecision, resetBatchDecisionForTest } from "./batchDecision";
import { resetTabViewsForTest, takeTabView } from "./factoryTabRequests";
import {
  configureFactoryShell,
  factoryTabId,
  factoryTabRoutes,
  openChangeRequestTab,
  openRunTab,
  resetFactoryTabsForTest,
  type FactoryShellRoutes,
} from "./factoryTabs";

let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };
let planFails: boolean;

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  resetTabViewsForTest();
  resetBatchDecisionForTest();
  planFails = false;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "get_delivery_source":
        return planFails ? Promise.reject("no_project_open") : Promise.resolve({ kind: "file", flowId: "plan", path: "plan" });
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body: JSON.stringify(PLAN_DOC), checksum: "c" });
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});

describe("the openers", () => {
  it("CRA-FR-TSGD: a task opens the tab of its feature and asks it to select the task", async () => {
    await openChangeRequestTab("t2");
    const target = { kind: "change_request" as const, itemId: "f1" };
    expect(routes.openTab).toHaveBeenCalledWith(target, "Change request");
    expect(takeTabView(factoryTabId(target))).toBe("t2");
  });

  it("CRA-FR-TSGD: a feature opens its own tab with no selection, and a defect is its own subject", async () => {
    await openChangeRequestTab("f1");
    await openChangeRequestTab("x1");
    expect(routes.openTab.mock.calls.map((c) => c[0])).toEqual([
      { kind: "change_request", itemId: "f1" },
      { kind: "change_request", itemId: "x1" },
    ]);
    expect(takeTabView(factoryTabId({ kind: "change_request", itemId: "f1" }))).toBeNull();
  });

  it("CRA-FR-TSGD: with no plan, the item is its own subject", async () => {
    planFails = true;
    await openChangeRequestTab("t2");
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "change_request", itemId: "t2" }, "Change request");
  });

  it("FRT-FR-RMCU: a run opens its tab with the view of the open", () => {
    openRunTab("r1", "failure");
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "r1" }, "Run");
    expect(takeTabView(factoryTabId({ kind: "run", runId: "r1" }))).toBe("failure");
  });

  it("BTD-FR-ZBAB: the batch route opens the batch decision on its change requests", () => {
    factoryTabRoutes(() => {}).openBatch?.(["t1", "t2"]);
    expect(batchDecisionRequest()?.itemIds).toEqual(["t1", "t2"]);
    closeBatchDecision();
    expect(batchDecisionRequest()).toBeNull();
    factoryTabRoutes(() => {}).openBatch?.([]);
    expect(batchDecisionRequest()).toBeNull();
  });
});
