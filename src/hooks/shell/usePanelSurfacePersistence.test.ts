// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { useState } from "react";
import type { LayoutPreferences, PanelSurface } from "../../types";
import { resetLogBufferForTest } from "../../logging";
import { resetLayoutPreferencesCache } from "../../state/layoutPreferences";
import { usePanelSurfacePersistence } from "./usePanelSurfacePersistence";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

let stored: Record<string, LayoutPreferences>;
let current: string;
let saves: Array<{ project: string; prefs: LayoutPreferences }>;
let releaseLoad: (() => void) | null | undefined;
let failLoad: boolean;

beforeEach(() => {
  stored = {};
  current = "/a";
  saves = [];
  releaseLoad = undefined;
  failLoad = false;
  resetLayoutPreferencesCache();
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "load_layout_preferences") {
      if (failLoad) return Promise.reject(new Error("unreadable"));
      const value = stored[current] ?? null;
      if (releaseLoad === undefined) return Promise.resolve(value);
      return new Promise((res) => {
        releaseLoad = () => res(value);
      });
    }
    if (cmd === "save_layout_preferences") {
      const prefs = args?.preferences as LayoutPreferences;
      saves.push({ project: current, prefs });
      stored[current] = prefs;
      return Promise.resolve();
    }
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

afterEach(() => {
  resetLayoutPreferencesCache();
  resetLogBufferForTest();
});

function setup(initialPath = "/a") {
  return renderHook(() => {
    const [projectPath, setProjectPath] = useState(initialPath);
    const [surface, setSurface] = useState<PanelSurface>("library");
    usePanelSurfacePersistence("ide", projectPath, surface, setSurface);
    /** The open of another project, as `loadProject` does it: one render. */
    const switchTo = (path: string) => {
      setSurface("library");
      setProjectPath(path);
    };
    return { surface, setSurface, switchTo };
  });
}

describe("usePanelSurfacePersistence", () => {
  it("OVW-FR-05, SNV-FR-RKWD: an open selects the saved surface and writes nothing back", async () => {
    stored["/a"] = { verticalPanelSurface: "notes" };
    const { result } = setup();
    await waitFor(() => expect(result.current.surface).toBe("notes"));
    expect(saves).toEqual([]);
  });

  it("OVW-FR-05: a missing, unknown or unreadable saved surface keeps the Project panel", async () => {
    for (const setUp of [
      () => {},
      () => (stored["/a"] = { verticalPanelSurface: "nonsense" }),
      () => (failLoad = true),
    ]) {
      stored = {};
      failLoad = false;
      saves = [];
      resetLayoutPreferencesCache();
      setUp();
      const view = setup();
      await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("load_layout_preferences"));
      await act(async () => {});
      expect(view.result.current.surface).toBe("library");
      // A save happens only once the read has landed: it proves the read
      // landed and left the Project panel in place.
      failLoad = false;
      act(() => view.result.current.setSurface("notes"));
      await waitFor(() => expect(saves).toHaveLength(1));
      expect(saves[0].prefs.verticalPanelSurface).toBe("notes");
      view.unmount();
      invokeMock.mockClear();
    }
  });

  it("SNV-FR-RKWD: a surface the author selects after the open is saved for the project", async () => {
    const { result } = setup();
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("load_layout_preferences"));
    await act(async () => {});
    act(() => result.current.setSurface("changes"));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0]).toEqual({ project: "/a", prefs: { verticalPanelSurface: "changes" } });
  });

  it("SNV-FR-RKWD: a surface the author selects before the saved one is read wins, and is saved", async () => {
    stored["/a"] = { verticalPanelSurface: "notes" };
    releaseLoad = null;
    const { result } = setup();
    await waitFor(() => expect(releaseLoad).not.toBeNull());
    act(() => result.current.setSurface("drafts"));
    await act(async () => releaseLoad?.());
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(result.current.surface).toBe("drafts");
    expect(saves[0].prefs.verticalPanelSurface).toBe("drafts");
  });

  it("SNV-FR-RKWD, OVW-FR-11: the reset of a switch to another project does not overwrite the saved surface", async () => {
    stored["/a"] = { verticalPanelSurface: "notes" };
    stored["/b"] = { verticalPanelSurface: "comments" };
    const { result } = setup();
    await waitFor(() => expect(result.current.surface).toBe("notes"));
    current = "/b";
    act(() => result.current.switchTo("/b"));
    await waitFor(() => expect(result.current.surface).toBe("comments"));
    expect(stored["/a"].verticalPanelSurface).toBe("notes");
    expect(saves).toEqual([]);
  });

  it("OVW-FR-12, SNV-FR-RKWD: the Project panel that a worktree switch selects is saved", async () => {
    stored["/a"] = { verticalPanelSurface: "notes" };
    const { result } = setup();
    await waitFor(() => expect(result.current.surface).toBe("notes"));
    act(() => result.current.setSurface("library"));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0]).toEqual({ project: "/a", prefs: { verticalPanelSurface: "library" } });
  });
});
