// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useState } from "react";
import type { Tab, WorkspaceState } from "../../types";
import { resetLogBufferForTest } from "../../logging";
import { resetTabScrollForTest, tabScrollOf, holdTabScroll } from "../../state/tabScroll";
import {
  WORKSPACE_SAVE_DELAY_MS,
  flushWorkspaceSave,
  resetWorkspaceSaveForTest,
} from "../../state/workspaceSave";
import { serializeStrip } from "../../state/workspaceSnapshot";
import { DASHBOARD_TAB } from "./tabRecords";
import { useWorkspacePersistence } from "./useWorkspacePersistence";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const fileA: Tab = { id: "art:a.md", label: "a.md", kind: "editor", artifactId: "a.md" };
const flowB: Tab = { id: "art:b.flow", label: "b", kind: "flow", artifactId: "b.flow" };
const diffA: Tab = {
  id: "diff:s:d.md",
  label: "Diff: d.md",
  kind: "diff",
  artifactId: "d.md",
  diff: { path: "d.md", name: "d.md", scope: { kind: "staged" }, comparisonLabel: "S" } as Tab["diff"],
};
const fileC: Tab = { id: "art:c.md", label: "c.md", kind: "editor", artifactId: "c.md" };

let stored: Record<string, WorkspaceState | null>;
let saved: WorkspaceState[];
let releaseLoad: (() => void) | null;
/** Hold each read of the saved strip until the test calls `releaseLoad`. */
let deferLoad: boolean;
let currentProject: string;
let failLoad: boolean;

beforeEach(() => {
  // Fake before any render, so every save timer is one the test owns. Time
  // still passes, so `waitFor` works.
  vi.useFakeTimers({ shouldAdvanceTime: true });
  stored = {};
  saved = [];
  releaseLoad = null;
  deferLoad = true;
  currentProject = "/p";
  failLoad = false;
  resetWorkspaceSaveForTest();
  resetLogBufferForTest();
  resetTabScrollForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "load_workspace_state") {
      if (failLoad) return Promise.reject(new Error("unreadable"));
      const value = stored[currentProject] ?? null;
      if (!deferLoad) return Promise.resolve(value);
      return new Promise((res) => {
        releaseLoad = () => res(value);
      });
    }
    if (cmd === "save_workspace_state") {
      saved.push(args?.state as WorkspaceState);
      return Promise.resolve();
    }
    if (cmd === "check_paths_exist") return Promise.resolve((args?.paths as string[]).map(() => true));
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

afterEach(() => {
  vi.useRealTimers();
  resetWorkspaceSaveForTest();
  resetLogBufferForTest();
});

function setup(initial: { screen?: "picker" | "ide"; projectPath?: string } = {}) {
  const sessions = { openTab: vi.fn() };
  const flows = { openTab: vi.fn() };
  const view = renderHook(
    ({ screen, projectPath }) => {
      const [tabs, setTabs] = useState<Tab[]>([DASHBOARD_TAB]);
      const [activeTab, setActiveTab] = useState("dashboard");
      const [pinnedTabs, setPinnedTabs] = useState<ReadonlySet<string>>(new Set());
      useWorkspacePersistence({
        screen,
        projectPath,
        tabs,
        activeTab,
        pinnedTabs,
        setTabs,
        setActiveTab,
        setPinnedTabs,
        sessions,
        flows,
      });
      return { tabs, activeTab, pinnedTabs, setTabs, setActiveTab };
    },
    { initialProps: { screen: initial.screen ?? "ide", projectPath: initial.projectPath ?? "/p" } },
  );
  return { ...view, sessions, flows };
}

describe("useWorkspacePersistence", () => {
  it("TAB-FR-HRVA, TAB-FR-BYTE, TAB-FR-35: an open restores the saved tabs, pins, scroll and active tab, and opens their sessions", async () => {
    holdTabScroll(fileA.id, "a.md\u0000wysiwyg", 240);
    stored["/p"] = serializeStrip([DASHBOARD_TAB, fileA, flowB, diffA], flowB.id, new Set([fileA.id]));
    resetTabScrollForTest();
    deferLoad = false;
    const { result, sessions, flows } = setup();
    await waitFor(() => expect(result.current.tabs).toHaveLength(4));
    expect(result.current.tabs.map((t) => t.id)).toEqual(["dashboard", fileA.id, flowB.id, diffA.id]);
    expect(result.current.activeTab).toBe(flowB.id);
    expect([...result.current.pinnedTabs]).toEqual([fileA.id]);
    expect(sessions.openTab).toHaveBeenCalledWith("a.md");
    expect(sessions.openTab).toHaveBeenCalledWith("d.md");
    expect(flows.openTab).toHaveBeenCalledWith("b.flow");
    expect(tabScrollOf(fileA.id, "a.md\u0000wysiwyg")).toBe(240);
  });

  it("TAB-FR-WQPN, OVW-FR-04: nothing is saved before the restore lands, so the fresh Dashboard strip never overwrites the saved one", async () => {
    stored["/p"] = serializeStrip([fileA], fileA.id, new Set());
    const { result } = setup();
    await waitFor(() => expect(releaseLoad).not.toBeNull());
    await act(() => flushWorkspaceSave());
    expect(saved).toEqual([]);
    await act(async () => releaseLoad?.());
    await waitFor(() => expect(result.current.activeTab).toBe(fileA.id));
  });

  it("TAB-FR-HRVA: a tab the author opens before the restore lands stays, after the restored tabs, and stays active", async () => {
    stored["/p"] = serializeStrip([DASHBOARD_TAB, fileA], fileA.id, new Set());
    const { result } = setup();
    await waitFor(() => expect(releaseLoad).not.toBeNull());
    act(() => {
      result.current.setTabs([DASHBOARD_TAB, fileC]);
      result.current.setActiveTab(fileC.id);
    });
    await act(async () => releaseLoad?.());
    await waitFor(() => expect(result.current.tabs).toHaveLength(3));
    expect(result.current.tabs.map((t) => t.id)).toEqual(["dashboard", fileA.id, fileC.id]);
    expect(result.current.activeTab).toBe(fileC.id);
  });

  it("TAB-FR-WQPN: after the restore, a change of the strip is saved after the delay", async () => {
    deferLoad = false;
    const { result } = setup();
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("load_workspace_state"));
    await act(async () => {});
    act(() => {
      result.current.setTabs([DASHBOARD_TAB, fileC]);
      result.current.setActiveTab(fileC.id);
    });
    await act(() => vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS));
    const last = saved[saved.length - 1];
    expect(last.activeTab).toBe(fileC.id);
    expect(last.tabs.map((t) => t.id)).toEqual(["dashboard", fileC.id]);
  });

  it("TAB-FR-WQPN: leaving the project stops the save, and a reopen restores again", async () => {
    stored["/p"] = serializeStrip([DASHBOARD_TAB, fileA], fileA.id, new Set());
    deferLoad = false;
    const { result, rerender } = setup();
    await waitFor(() => expect(result.current.activeTab).toBe(fileA.id));
    rerender({ screen: "picker", projectPath: "" });
    saved = [];
    await act(() => flushWorkspaceSave());
    expect(saved).toEqual([]);
    rerender({ screen: "ide", projectPath: "/p" });
    await waitFor(() =>
      expect(invokeMock.mock.calls.filter(([c]) => c === "load_workspace_state")).toHaveLength(2),
    );
  });

  it("TAB-FR-HRVA, OVW-FR-11: a restore that lands after a switch to another project is not applied, and the new project's strip is", async () => {
    stored["/p"] = serializeStrip([DASHBOARD_TAB, fileA], fileA.id, new Set());
    stored["/q"] = serializeStrip([DASHBOARD_TAB, fileC], fileC.id, new Set());
    const { result, rerender } = setup();
    await waitFor(() => expect(releaseLoad).not.toBeNull());
    const first = releaseLoad;
    releaseLoad = null;
    currentProject = "/q";
    rerender({ screen: "ide", projectPath: "/q" });
    await waitFor(() => expect(releaseLoad).not.toBeNull());
    // The stale read lands first, then the read of the new project.
    await act(async () => first?.());
    await act(async () => releaseLoad?.());
    await waitFor(() => expect(result.current.activeTab).toBe(fileC.id));
    expect(result.current.tabs.map((t) => t.id)).toEqual(["dashboard", fileC.id]);
    await act(() => flushWorkspaceSave());
    expect(saved[saved.length - 1].tabs.map((t) => t.id)).toEqual(["dashboard", fileC.id]);
  });

  it("TAB-FR-HRVA, TAB-FR-BYTE: a restored tab the author already opened is not opened twice, and the author's active tab wins", async () => {
    stored["/p"] = serializeStrip([DASHBOARD_TAB, fileA, fileC], fileC.id, new Set());
    const { result, sessions } = setup();
    await waitFor(() => expect(releaseLoad).not.toBeNull());
    act(() => {
      result.current.setTabs([DASHBOARD_TAB, fileA]);
      result.current.setActiveTab(fileA.id);
    });
    await act(async () => releaseLoad?.());
    await waitFor(() => expect(result.current.tabs).toHaveLength(3));
    expect(result.current.tabs.map((t) => t.id)).toEqual(["dashboard", fileA.id, fileC.id]);
    expect(result.current.activeTab).toBe(fileA.id);
    expect(sessions.openTab).not.toHaveBeenCalledWith("a.md");
    expect(sessions.openTab).toHaveBeenCalledWith("c.md");
  });

  it("TAB-FR-WQPN: a strip reset with the project unchanged runs no restore, and the save records the Dashboard strip", async () => {
    stored["/p"] = serializeStrip([DASHBOARD_TAB, fileA], fileA.id, new Set());
    deferLoad = false;
    const { result } = setup();
    await waitFor(() => expect(result.current.activeTab).toBe(fileA.id));
    act(() => {
      result.current.setTabs([DASHBOARD_TAB]);
      result.current.setActiveTab(DASHBOARD_TAB.id);
    });
    await act(() => vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS));
    expect(invokeMock.mock.calls.filter(([c]) => c === "load_workspace_state")).toHaveLength(1);
    const last = saved[saved.length - 1];
    expect(last.tabs.map((t) => t.id)).toEqual(["dashboard"]);
    expect(last.activeTab).toBe("dashboard");
  });

  it("TAB-FR-WQPN: after a failed read of the saved strip, nothing is saved over it", async () => {
    failLoad = true;
    const { result } = setup();
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("load_workspace_state"));
    await act(async () => {});
    act(() => {
      result.current.setTabs([DASHBOARD_TAB, fileC]);
      result.current.setActiveTab(fileC.id);
    });
    await act(() => vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS * 2));
    await act(() => flushWorkspaceSave());
    expect(saved).toEqual([]);
  });
});
