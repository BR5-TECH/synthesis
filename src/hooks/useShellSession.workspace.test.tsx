import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { useShellSession } from "./useShellSession";
import { resetPanelReveals } from "../state/panelReveal";
import { resetDraftProposals } from "../state/draftProposals";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import {
  WORKSPACE_SAVE_DELAY_MS,
  flushWorkspaceSave,
  resetWorkspaceSaveForTest,
} from "../state/workspaceSave";
import { resetSelectionFollowsTab } from "../state/selectionFollowsTab";
import { serializeStrip } from "../state/workspaceSnapshot";
import { DASHBOARD_TAB } from "./shell/tabRecords";
import { handle, seedDirty } from "../test/shellSessionFixtures";
import type { LayoutPreferences, Tab, WorkspaceState, WorktreeContext } from "../types";

// TAB-FR-WQPN / TAB-FR-BYTE / OVW-FR-12: the save and restore of the strip as
// the shell drives them, through the teardown paths that hold and release it.
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
// Mocked, as in the other shell suites, so no log flush timer outlives a test.
// `logDebug` is kept: the SNV-FR-65 follow reports itself through it.
const logDebugMock = vi.fn();
vi.mock("../logging", () => ({
  logDebug: (...args: unknown[]) => logDebugMock(...args),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
  flushLogs: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const fileA: Tab = { id: "art:a.md", label: "a.md", kind: "editor", artifactId: "a.md" };
const fileB: Tab = { id: "art:b.md", label: "b.md", kind: "editor", artifactId: "b.md" };

let savedStrip: WorkspaceState | null;
let layout: LayoutPreferences | null;
let writes: WorkspaceState[];
let failWrites: Set<string>;

beforeEach(() => {
  // Fake from the start, so every save timer of the test is one the test owns.
  // Time still passes, so `waitFor` works.
  vi.useFakeTimers({ shouldAdvanceTime: true });
  logDebugMock.mockReset();
  resetSelectionFollowsTab();
  resetPanelReveals();
  resetDraftProposals();
  resetLayoutPreferencesCache();
  resetWorkspaceSaveForTest();
  savedStrip = null;
  layout = null;
  writes = [];
  failWrites = new Set();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    switch (cmd) {
      case "load_workspace_state":
        return savedStrip;
      case "save_workspace_state":
        writes.push(args?.state as WorkspaceState);
        return undefined;
      case "check_paths_exist":
        return (args?.paths as string[]).map(() => true);
      case "load_layout_preferences":
        return layout;
      case "save_artifact_contents":
        if (failWrites.has(args?.id as string)) throw new Error("disk full");
        return { checksum: "ck-saved" };
      default:
        // The shell reads much more on an open; none of it matters here.
        return undefined;
    }
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  resetWorkspaceSaveForTest();
  resetLayoutPreferencesCache();
});

const lastWrite = () => writes[writes.length - 1];

/**
 * Let the save delay pass. A flush is not used here: it writes even while a
 * teardown holds the save, and the hold is what these tests check.
 */
const passDelay = () => act(() => vi.advanceTimersByTimeAsync(WORKSPACE_SAVE_DELAY_MS));

/** Open the project and wait until its (empty) restore has landed. */
async function openProject() {
  const view = renderHook(() => useShellSession());
  act(() => view.result.current.loadProject(handle("acme", "/acme")));
  await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("load_workspace_state"));
  // The save is bound once the restore lands: a flush then writes the strip.
  await waitFor(async () => {
    await flushWorkspaceSave();
    expect(writes.length).toBeGreaterThan(0);
  });
  return view.result;
}

const context = (): WorktreeContext =>
  ({ worktrees: [{ path: "/acme-wt", isActive: true }] }) as unknown as WorktreeContext;

describe("useShellSession: the save of the tab strip across teardowns", () => {
  it("TAB-FR-WQPN, OVW-FR-12: after a worktree switch the strip that remains is saved again", async () => {
    const result = await openProject();
    act(() => result.current.openArtifact({ id: "a.md", name: "a.md" }));
    await act(async () => {
      await result.current.switchWorktree(async () => context());
    });
    expect(result.current.tabs.map((t) => t.id)).toEqual(["dashboard"]);
    act(() => result.current.openArtifact({ id: "b.md", name: "b.md" }));
    await passDelay();
    expect(lastWrite().tabs.map((t) => t.id)).toEqual(["dashboard", fileB.id]);
  });

  it("TAB-FR-WQPN, OVW-FR-12: after a worktree switch that fails the strip is saved again", async () => {
    const result = await openProject();
    await act(async () => {
      await result.current.switchWorktree(async () => {
        throw new Error("checkout failed");
      });
    });
    act(() => result.current.openArtifact({ id: "b.md", name: "b.md" }));
    await passDelay();
    expect(lastWrite().tabs.map((t) => t.id)).toEqual(["dashboard", fileB.id]);
  });

  it("TAB-FR-WQPN: a teardown that a blocked write cancels does not stop later saves", async () => {
    const result = await openProject();
    act(() => result.current.openArtifact({ id: "a.md", name: "a.md" }));
    seedDirty(result.current.sessions, "a.md", "v1");
    failWrites.add("a.md");
    let proceed = true;
    await act(async () => {
      proceed = await result.current.flushBeforeTeardown();
    });
    expect(proceed).toBe(false);
    act(() => result.current.openArtifact({ id: "b.md", name: "b.md" }));
    await passDelay();
    expect(lastWrite().tabs.map((t) => t.id)).toEqual(["dashboard", fileA.id, fileB.id]);
  });

  it("TAB-FR-WQPN: an exit writes the strip before it answers the held quit", async () => {
    const result = await openProject();
    act(() => result.current.openArtifact({ id: "a.md", name: "a.md" }));
    invokeMock.mockClear();
    await act(async () => {
      await result.current.requestExit();
    });
    const order = invokeMock.mock.calls
      .map((c) => c[0] as string)
      .filter((c) => c === "save_workspace_state" || c === "finish_exit");
    expect(order).toEqual(["save_workspace_state", "finish_exit"]);
    expect(lastWrite().tabs.map((t) => t.id)).toEqual(["dashboard", fileA.id]);
  });

  it("TAB-FR-WQPN, OVW-FR-11: a project switch writes the strip when it goes on, and not when it is blocked", async () => {
    const result = await openProject();
    act(() => result.current.openArtifact({ id: "a.md", name: "a.md" }));
    seedDirty(result.current.sessions, "a.md", "v1");
    failWrites.add("a.md");
    writes = [];
    await act(async () => {
      await result.current.flushBeforeTeardown();
    });
    expect(writes).toEqual([]);
    failWrites.clear();
    let proceed = false;
    await act(async () => {
      proceed = await result.current.flushBeforeTeardown();
    });
    expect(proceed).toBe(true);
    expect(lastWrite().tabs.map((t) => t.id)).toEqual(["dashboard", fileA.id]);
  });
});

describe("useShellSession: the restore of the tab strip", () => {
  it("TAB-FR-BYTE, SNV-FR-RKWD: the restored active tab does not move the restored panel surface", async () => {
    layout = { verticalPanelSurface: "notes" };
    savedStrip = serializeStrip([DASHBOARD_TAB, fileA], fileA.id, new Set());
    const { result } = renderHook(() => useShellSession());
    act(() => result.current.loadProject(handle("acme", "/acme")));
    await waitFor(() => expect(result.current.activeTab).toBe(fileA.id));
    await waitFor(() => expect(result.current.panelSurface).toBe("notes"));
    await act(async () => {});
    expect(result.current.panelSurface).toBe("notes");
    // SNV-FR-65: the restore is not an activation, so the panel does not follow.
    expect(
      logDebugMock.mock.calls.filter(([, message]) => message === "vertical panel following active tab"),
    ).toEqual([]);
  });
});
