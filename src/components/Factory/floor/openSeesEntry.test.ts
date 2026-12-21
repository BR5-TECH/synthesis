/**
 * The "Sees" chip of an ad-hoc item (`FFL-factory-floor.md` FFL-FR-PLMV).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { resetLogBufferForTest } from "../../../logging";
import { configureFactoryShell, resetFactoryTabsForTest, type FactoryShellRoutes } from "../../../state/factoryTabs";
import { factoryState, item } from "../../../test/factoryFixtures";
import type { FactoryState } from "../../../types";
import { openSeesEntry } from "./openSeesEntry";

let state: FactoryState;
let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

beforeEach(() => {
  resetLogBufferForTest();
  resetFactoryTabsForTest();
  state = factoryState({
    items: [
      item("AH-1", "adhoc", { name: "One", status: "awaiting_merge", runs: ["r-1"] }),
      item("AH-2", "adhoc", { name: "Two", status: "running", runs: ["r-2"] }),
      item("AH-3", "adhoc", { name: "Three", status: "ready" }),
    ],
    order: ["AH-1", "AH-2", "AH-3"],
  });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "get_factory_state") return Promise.resolve(structuredClone(state));
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
  routes = { openTab: vi.fn(), relabel: vi.fn(), close: vi.fn(), openFile: vi.fn(), openRun: vi.fn(), openRuns: vi.fn(), showPlanItem: vi.fn() };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});

const chip = (ref: string) => ({ kind: "item", label: ref, ref });

describe("the Sees chip of an ad-hoc item", () => {
  it("FFL-FR-PLMV: AH-<n> opens the merge decision tab where the item waits for its pull request", async () => {
    await openSeesEntry(chip("AH-1"));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "merge", itemId: "AH-1" }, expect.any(String));
    expect(routes.showPlanItem).not.toHaveBeenCalled();
  });

  it("FFL-FR-PLMV: AH-<n> opens the run tab of its latest run, and nothing where the item has no run", async () => {
    await openSeesEntry(chip("AH-2"));
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "r-2" }, expect.any(String));
    routes.openTab.mockClear();
    await openSeesEntry(chip("AH-3"));
    expect(routes.openTab).not.toHaveBeenCalled();
    expect(routes.showPlanItem).not.toHaveBeenCalled();
  });
});
