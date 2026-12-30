/**
 * The Factory tabs and their routes (`TAB-tabs.md` TAB-FR-02, TAB-FR-RHHY,
 * TAB-FR-LQME; `HLE-hld-editor.md` HLE-FR-ESMW, HLE-FR-MKCV, HLE-FR-RKBB;
 * `RMP-roadmap-proposal.md` RMP-FR-HRGM).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { createFactoryTabActions, factoryTabRecord } from "../hooks/shell/factoryTabActions";
import type { FactoryTabTarget, Tab } from "../types";
import { consumePendingFocus } from "./discussionFocus";
import { getDiscussionSession } from "./discussionSession";
import { factoryGone } from "./factoryRestore";
import {
  configureFactoryShell,
  factoryTabId,
  openFactoryTab,
  openHldFile,
  openRoadmapProposal,
  openRunTab,
  relabelFactoryTab,
  resetFactoryTabsForTest,
  routeFactoryFromTab,
  runEntryRequestId,
  takeHldRequest,
  type FactoryShellRoutes,
} from "./factoryTabs";
import { resetTabViewsForTest, takeTabView } from "./factoryTabRequests";
import { resetToasts, visibleToasts } from "./toasts";
import { parseTab, serializeStrip } from "./workspaceSnapshot";
import { factoryState } from "../test/factoryFixtures";

const ALL: FactoryTabTarget[] = [
  { kind: "roadmap", discussionId: "d1", subject: null },
  { kind: "feature", discussionId: "d1", rowKey: "pp1:F-1" },
  { kind: "plan_feature", itemId: "f1" },
  { kind: "change_request", itemId: "t1" },
  { kind: "run", runId: "r1" },
  { kind: "merge", itemId: "t1" },
  { kind: "reconcile" },
  { kind: "request", requestId: "q1" },
  { kind: "conflicts" },
  { kind: "drift", checkId: "dc1" },
];

let routes: { [K in keyof FactoryShellRoutes]: ReturnType<typeof vi.fn> };

beforeEach(() => {
  resetFactoryTabsForTest();
  resetTabViewsForTest();
  resetToasts();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected ${cmd}`)),
  );
  routes = {
    openTab: vi.fn(),
    relabel: vi.fn(),
    close: vi.fn(),
    openFile: vi.fn(),
    openRun: vi.fn(),
    openRuns: vi.fn(),
    showPlanItem: vi.fn(),
  };
  configureFactoryShell(routes as unknown as FactoryShellRoutes);
});

function strip(initial: Tab[] = [{ id: "dashboard", label: "Dashboard" }]) {
  const state = { tabs: initial, active: "dashboard" };
  const tabsRef = { current: state.tabs };
  const actions = createFactoryTabActions({
    tabsRef,
    setTabs: (next) => {
      state.tabs = typeof next === "function" ? next(state.tabs) : next;
      tabsRef.current = state.tabs;
    },
    setActiveTab: (next) => {
      state.active = typeof next === "function" ? next(state.active) : next;
    },
    activateTab: (id) => {
      state.active = id;
    },
  });
  return { state, actions };
}

describe("Factory tabs", () => {
  it("TAB-FR-02, TAB-FR-RHHY: each Factory kind is a tab of its own, identified by its subject alone", () => {
    const ids = ALL.map(factoryTabId);
    expect(new Set(ids).size).toBe(ALL.length);
    expect(factoryTabId({ kind: "run", runId: "r1" })).toBe(factoryTabId({ kind: "run", runId: "r1" }));
    expect(factoryTabId({ kind: "run", runId: "r1" })).not.toBe(factoryTabId({ kind: "run", runId: "r2" }));
  });

  it("TAB-FR-RHHY: a request to open a subject that shows already focuses its tab and adds none", () => {
    const { state, actions } = strip();
    const target: FactoryTabTarget = { kind: "change_request", itemId: "t1" };
    actions.openTab(target, "Task");
    actions.openTab({ kind: "run", runId: "r1" }, "Run");
    actions.openTab(target, "Task");
    expect(state.tabs.map((t) => t.id)).toEqual(["dashboard", factoryTabId(target), factoryTabId({ kind: "run", runId: "r1" })]);
    expect(state.active).toBe(factoryTabId(target));
    actions.relabel(target, "Task · Tokenize");
    expect(state.tabs[1].label).toBe("Task · Tokenize");
    actions.close(target);
    expect(state.tabs.map((t) => t.id)).toEqual(["dashboard", factoryTabId({ kind: "run", runId: "r1" })]);
  });

  it("TAB-FR-LQME: a Factory tab holds no editing session, so Save has no target; it is saved and read back", () => {
    for (const target of ALL) {
      const record = factoryTabRecord(target, "x");
      expect(record.kind).toBe("factory");
      expect(record.artifactId).toBeUndefined();
      expect(record.draftId).toBeUndefined();
      const saved = serializeStrip([record], record.id, new Set()).tabs[0];
      expect(parseTab(saved)?.tab.factory).toEqual(target);
    }
  });

  it("TAB-FR-LQME: a restored Factory tab whose subject is gone is dropped; a read that fails keeps it", async () => {
    invokeMock.mockImplementation((cmd: string, args: { discussionId?: string; requestId?: string; checkId?: string } = {}) => {
      if (cmd === "get_factory_state") return Promise.resolve(factoryState());
      if (cmd === "get_intake_request")
        return Promise.reject({ code: args.requestId === "gone" ? "unknown_request" : "factory_state_unavailable", message: "" });
      if (cmd === "read_drift_check") return Promise.reject({ code: args.checkId === "gone" ? "unknown_check" : "factory_state_unavailable", message: "" });
      if (cmd === "read_discussion")
        return args.discussionId === "gone" ? Promise.reject("discussion_not_found") : args.discussionId === "flaky" ? Promise.reject("io_error") : Promise.resolve({ id: args.discussionId });
      return Promise.reject(new Error(`unexpected ${cmd}`));
    });
    const tabs = [
      factoryTabRecord({ kind: "change_request", itemId: "t1" }, "a"),
      factoryTabRecord({ kind: "change_request", itemId: "zz" }, "b"),
      factoryTabRecord({ kind: "run", runId: "r-t1" }, "c"),
      factoryTabRecord({ kind: "run", runId: "r-zz" }, "d"),
      factoryTabRecord({ kind: "roadmap", discussionId: "gone", subject: null }, "e"),
      factoryTabRecord({ kind: "roadmap", discussionId: "flaky", subject: null }, "f"),
      factoryTabRecord({ kind: "feature", discussionId: "d1", rowKey: "pp:F" }, "g"),
      factoryTabRecord({ kind: "request", requestId: "gone" }, "h"),
      factoryTabRecord({ kind: "conflicts" }, "j"),
      factoryTabRecord({ kind: "drift", checkId: "gone" }, "k"),
      factoryTabRecord({ kind: "drift", checkId: "flaky" }, "l"),
      factoryTabRecord({ kind: "request", requestId: "flaky" }, "i"),
    ];
    const gone = await factoryGone(tabs);
    expect([...gone].sort()).toEqual(
      [factoryTabId({ kind: "change_request", itemId: "zz" }), factoryTabId({ kind: "run", runId: "r-zz" }), factoryTabId({ kind: "roadmap", discussionId: "gone", subject: null }), factoryTabId({ kind: "request", requestId: "gone" }), factoryTabId({ kind: "drift", checkId: "gone" })].sort(),
    );
  });
});

describe("Factory routes", () => {
  it("TAB-FR-RHHY: a surface opens a Factory tab through the shell", () => {
    openFactoryTab({ kind: "reconcile" });
    relabelFactoryTab({ kind: "reconcile" }, "Reconcile · 3");
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "reconcile" }, "Reconcile");
    expect(routes.relabel).toHaveBeenCalledWith({ kind: "reconcile" }, "Reconcile · 3");
  });

  it("RMP-FR-HRGM, HLE-FR-RKBB: the roadmap tab reads its discussion by surface, and the task goes into its composer, focused", async () => {
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "open_factory_discussion" ? Promise.resolve({ id: "disc-r" }) : Promise.resolve(),
    );
    await expect(openRoadmapProposal(null, "Propose FA-3.")).resolves.toBe(true);
    expect(invokeMock).toHaveBeenCalledWith("open_factory_discussion", {
      target: { kind: "factory", surface: "roadmap", subject: null },
    });
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "roadmap", discussionId: "disc-r", subject: null }, "Roadmap proposal");
    expect(getDiscussionSession("disc-r").body).toBe("Propose FA-3.");
    expect(consumePendingFocus("disc-r")).toBe("composer");
    // RMP-FR-HRGM: nothing is sent.
    expect(invokeMock.mock.calls.map((c) => c[0])).not.toContain("add_comment");
  });

  it("RMP-FR-HRGM: a refusal opens no tab and shows an Error toast", async () => {
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "open_factory_discussion" ? Promise.reject({ code: "no_project_open", message: "No project is open." }) : Promise.resolve(),
    );
    await expect(openRoadmapProposal("m1")).resolves.toBe(false);
    expect(routes.openTab).not.toHaveBeenCalled();
    expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([["Error", "Roadmap proposal not opened"]]);
  });

  it("HLE-FR-ESMW, HLE-FR-MKCV: an HLD file opens with a request that its tab takes once", () => {
    openHldFile("docs/HLD.md", { gapFilter: true });
    openHldFile("server/HLD.md", { featureId: "SV-1" });
    openHldFile("other/HLD.md");
    expect(routes.openFile.mock.calls).toEqual([["docs/HLD.md"], ["server/HLD.md"], ["other/HLD.md"]]);
    expect(takeHldRequest("docs/HLD.md")).toEqual({ gapFilter: true });
    expect(takeHldRequest("docs/HLD.md")).toBeNull();
    expect(takeHldRequest("server/HLD.md")).toEqual({ featureId: "SV-1" });
    expect(takeHldRequest("other/HLD.md")).toBeNull();
  });

  it("HLE-FR-JAHM, RMP-FR-VHAE, FRT-FR-RMCU: a route from a tab opens the feature tab of a plan feature, and the run tab of a run", () => {
    routeFactoryFromTab({ kind: "plan_feature", itemId: "f1" });
    routeFactoryFromTab({ kind: "run", runId: "r1", view: "run" });
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "plan_feature", itemId: "f1" }, "Feature");
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "r1" }, "Run");
    expect(routes.openRun).not.toHaveBeenCalled();
  });

  it("DCC-FR-ZIOD, FRT-FR-RMCU: an open of a run with an entry leaves a request for its view and one for the entry", () => {
    const tabId = factoryTabId({ kind: "run", runId: "r1" });
    openRunTab("r1", "run", "follow_up:f1");
    expect(routes.openTab).toHaveBeenCalledWith({ kind: "run", runId: "r1" }, "Run");
    expect(takeTabView(tabId)).toBe("run");
    expect(takeTabView(runEntryRequestId(tabId))).toBe("follow_up:f1");
    openRunTab("r1", "question");
    expect(takeTabView(tabId)).toBe("question");
    expect(takeTabView(runEntryRequestId(tabId))).toBeNull();
  });

  it("WQU-FR-HFMJ: the add flow goes to the shell with the kind, or shows the milestone where the shell has no add flow", () => {
    routeFactoryFromTab({ kind: "plan_add", milestoneId: "m1", itemKind: "task" });
    expect(routes.showPlanItem).toHaveBeenCalledWith("m1");
    const addPlanItem = vi.fn();
    configureFactoryShell({ ...routes, addPlanItem } as unknown as FactoryShellRoutes);
    routeFactoryFromTab({ kind: "plan_add", milestoneId: "m1", itemKind: "feature" });
    expect(addPlanItem).toHaveBeenCalledWith("m1", "feature");
    expect(routes.showPlanItem).toHaveBeenCalledTimes(1);
  });
});
