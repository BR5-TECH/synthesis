// @vitest-environment jsdom
/**
 * DPN-FR-AREM: the Documents panel keeps its filter text and the folders the
 * user toggled per project, saves them after a short pause, and restores them
 * the first time the panel reads them for the project.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";

import {
  DOCUMENTS_PANEL_SAVE_DELAY_MS,
  flushDocumentsPanelSave,
  resetDocumentsPanelStateForTest,
  useDocumentsPanelState,
} from "./documentsPanelState";
import { resetLayoutPreferencesCache } from "./layoutPreferences";
import type { LayoutPreferences } from "../types";

const logWarn = vi.fn();
const logDebug = vi.fn();
vi.mock("../logging", () => ({
  logDebug: (...args: unknown[]) => logDebug(...args),
  logInfo: vi.fn(),
  logWarn: (...args: unknown[]) => logWarn(...args),
  logError: vi.fn(),
}));

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

/** The record of each project slot, as the backend holds it. */
let slots: Map<string, LayoutPreferences>;
/** The slot the backend answers for: the project open now. */
let openSlot: string;
/** Every record handed to `save_layout_preferences`, with its slot. */
let saved: { slot: string; record: LayoutPreferences }[];
let saveFails: boolean;

beforeEach(() => {
  slots = new Map();
  openSlot = "/a";
  saved = [];
  saveFails = false;
  logWarn.mockReset();
  logDebug.mockReset();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "load_layout_preferences") return slots.get(openSlot) ?? null;
    if (cmd === "save_layout_preferences") {
      if (saveFails) throw new Error("disk full");
      const record = args?.preferences as LayoutPreferences;
      slots.set(openSlot, record);
      saved.push({ slot: openSlot, record });
      return undefined;
    }
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
  resetLayoutPreferencesCache();
  resetDocumentsPanelStateForTest();
});

afterEach(() => {
  vi.useRealTimers();
  resetDocumentsPanelStateForTest();
  resetLayoutPreferencesCache();
});

/** Let the pending reads settle, with fake timers on. */
async function flush(): Promise<void> {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
}

/** Let the pause pass, and the save it starts run to its end. */
async function passPause(): Promise<void> {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(DOCUMENTS_PANEL_SAVE_DELAY_MS);
  });
}

describe("restoring the panel state (DPN-FR-AREM)", () => {
  it("DPN-FR-AREM: restores the saved filter and folders, and an untoggled folder starts expanded", async () => {
    slots.set("/a", { documentsPanel: { filter: "api", folders: { "src/a": false, "src/b": true } } });

    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    await waitFor(() => expect(result.current.filter).toBe("api"));
    expect(result.current.isExpanded("src/a")).toBe(false);
    expect(result.current.isExpanded("src/b")).toBe(true);
    expect(result.current.isExpanded("src/c")).toBe(true);
    // Restoring writes nothing back.
    expect(saved).toHaveLength(0);
  });

  it("DPN-FR-AREM: a change the user made before the saved state arrived keeps the user's value", async () => {
    vi.useFakeTimers();
    slots.set("/a", { documentsPanel: { filter: "old", folders: { "src/a": true, "src/b": false } } });
    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    act(() => {
      result.current.setFilter("new");
      result.current.setExpanded("src/a", false);
    });
    await flush();

    expect(result.current.isExpanded("src/b")).toBe(false);
    expect(result.current.filter).toBe("new");
    expect(result.current.isExpanded("src/a")).toBe(false);

    await passPause();
    expect(saved).toHaveLength(1);
    expect(saved[0].record.documentsPanel).toEqual({
      filter: "new",
      folders: { "src/a": false, "src/b": false },
    });
  });

  it("DPN-FR-AREM, DPN-FR-NQPS: the restore log holds no filter text and no folder", async () => {
    slots.set("/a", { documentsPanel: { filter: "secret-filter", folders: { "secret/folder": false } } });
    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    await waitFor(() => expect(result.current.filter).toBe("secret-filter"));
    expect(logDebug).toHaveBeenCalledWith(["frontend"], "restored the documents panel state", {
      hasFilter: true,
      folders: 1,
    });
    expect(JSON.stringify(logDebug.mock.calls)).not.toMatch(/secret/);
  });

  it("DPN-FR-AREM: a saved value of the wrong kind is ignored", async () => {
    slots.set("/a", {
      documentsPanel: {
        filter: 7 as unknown as string,
        folders: { "src/a": "no" as unknown as boolean, "src/b": false },
      },
    });
    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    await waitFor(() => expect(result.current.isExpanded("src/b")).toBe(false));
    expect(result.current.filter).toBe("");
    expect(result.current.isExpanded("src/a")).toBe(true);
  });

  it("DPN-FR-AREM: the state survives the panel unmounting and mounting again, and a pending save still runs", async () => {
    vi.useFakeTimers();
    const first = renderHook(() => useDocumentsPanelState("/a"));
    act(() => first.result.current.setFilter("keep"));
    first.unmount();

    const second = renderHook(() => useDocumentsPanelState("/a"));
    expect(second.result.current.filter).toBe("keep");
    await passPause();
    expect(saved.map((s) => s.record.documentsPanel?.filter)).toEqual(["keep"]);
  });

  it("DPN-FR-AREM: a panel whose project changes while mounted shows the state of the new project", async () => {
    vi.useFakeTimers();
    slots.set("/a", { documentsPanel: { filter: "alpha", folders: {} } });
    slots.set("/b", { documentsPanel: { filter: "beta", folders: {} } });
    const { result, rerender } = renderHook(({ key }) => useDocumentsPanelState(key), {
      initialProps: { key: "/a" },
    });
    await flush();
    expect(result.current.filter).toBe("alpha");

    openSlot = "/b";
    rerender({ key: "/b" });
    await flush();
    expect(result.current.filter).toBe("beta");
  });

  it("DPN-FR-AREM: a save after a failed read keeps the folders and the filter stored before", async () => {
    vi.useFakeTimers();
    slots.set("/a", { documentsPanel: { filter: "kept", folders: { "src/old": false } } });
    let reads = 0;
    const answer = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "load_layout_preferences" && reads++ === 0) return Promise.reject(new Error("busy"));
      return answer(cmd, args);
    });
    const { result } = renderHook(() => useDocumentsPanelState("/a"));
    await flush();
    expect(result.current.filter).toBe("");

    act(() => result.current.setExpanded("src/new", false));
    await passPause();

    expect(saved).toHaveLength(1);
    expect(saved[0].record.documentsPanel).toEqual({
      filter: "kept",
      folders: { "src/old": false, "src/new": false },
    });
  });
});

describe("saving the panel state (DPN-FR-AREM)", () => {
  it("DPN-FR-AREM: a burst of changes is saved once, after the pause", async () => {
    vi.useFakeTimers();
    slots.set("/a", { verticalPanelFraction: 0.4 });
    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    act(() => {
      result.current.setFilter("a");
      result.current.setFilter("ap");
      result.current.setExpanded("src/a", false);
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(DOCUMENTS_PANEL_SAVE_DELAY_MS - 1);
    });
    expect(saved).toHaveLength(0);

    await passPause();

    expect(saved).toHaveLength(1);
    expect(saved[0].record).toEqual({
      verticalPanelFraction: 0.4,
      documentsPanel: { filter: "ap", folders: { "src/a": false } },
    });
  });

  it("DPN-FR-AREM: a save keeps the folders an earlier session saved", async () => {
    vi.useFakeTimers();
    slots.set("/a", { documentsPanel: { filter: "", folders: { "src/old": false } } });
    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    act(() => result.current.setExpanded("src/new", false));
    await passPause();

    expect(saved).toHaveLength(1);
    expect(saved[0].record.documentsPanel).toEqual({
      filter: "",
      folders: { "src/old": false, "src/new": false },
    });
  });

  it("DPN-FR-AREM: a folder closed for the filter text alone is not saved", async () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useDocumentsPanelState("/a"));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });

    act(() => result.current.setFilterCollapsed("src/a", true));
    await passPause();

    expect(result.current.isFilterCollapsed("src/a")).toBe(true);
    expect(saved).toHaveLength(0);
  });

  it("DPN-FR-AREM, DPN-FR-NQPS: a failed save keeps the state on screen and logs a warning without the filter text", async () => {
    vi.useFakeTimers();
    saveFails = true;
    const { result } = renderHook(() => useDocumentsPanelState("/a"));

    act(() => result.current.setFilter("secret-name"));
    await passPause();

    expect(result.current.filter).toBe("secret-name");
    expect(logWarn).toHaveBeenCalledWith(
      ["frontend"],
      "the documents panel state was not stored",
      expect.anything(),
    );
    const records = JSON.stringify([...logWarn.mock.calls, ...logDebug.mock.calls]);
    expect(records).not.toContain("secret-name");
  });

  it("DPN-FR-AREM: a panel with no project saves nothing and reads nothing", async () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useDocumentsPanelState());

    act(() => result.current.setFilter("x"));
    await passPause();

    expect(result.current.filter).toBe("x");
    expect(invokeMock.mock.calls.filter((c) => c[0] !== "append_log_records")).toHaveLength(0);
  });
});

describe("separate projects (DPN-FR-AREM)", () => {
  it("DPN-FR-AREM: two projects do not share the filter or the folders", async () => {
    vi.useFakeTimers();
    slots.set("/a", { documentsPanel: { filter: "alpha", folders: { "src/x": false } } });
    slots.set("/b", { documentsPanel: { filter: "beta", folders: {} } });

    const a = renderHook(() => useDocumentsPanelState("/a"));
    await flush();
    expect(a.result.current.filter).toBe("alpha");
    a.unmount();

    openSlot = "/b";
    const b = renderHook(() => useDocumentsPanelState("/b"));
    await flush();
    expect(b.result.current.filter).toBe("beta");
    expect(b.result.current.isExpanded("src/x")).toBe(true);

    act(() => b.result.current.setExpanded("src/y", false));
    await passPause();
    b.unmount();
    // The save of the second project holds its own state alone.
    expect(saved).toHaveLength(1);
    expect(saved[0]).toEqual({
      slot: "/b",
      record: { documentsPanel: { filter: "beta", folders: { "src/y": false } } },
    });

    // Back in the first project, its own state is still there, without the
    // second project's folder.
    openSlot = "/a";
    const again = renderHook(() => useDocumentsPanelState("/a"));
    expect(again.result.current.filter).toBe("alpha");
    expect(again.result.current.isExpanded("src/x")).toBe(false);
    expect(again.result.current.isExpanded("src/y")).toBe(true);
  });

  it("DPN-FR-AREM: a change in one project does not show in, or save, the other project's panel", async () => {
    vi.useFakeTimers();
    slots.set("/a", { documentsPanel: { filter: "alpha", folders: {} } });
    const a = renderHook(() => useDocumentsPanelState("/a"));
    await flush();
    a.unmount();

    openSlot = "/b";
    const b = renderHook(() => useDocumentsPanelState("/b"));
    act(() => b.result.current.setFilter("only-b"));
    await passPause();

    expect(saved.map((s) => s.slot)).toEqual(["/b"]);
    expect(slots.get("/a")?.documentsPanel?.filter).toBe("alpha");
    openSlot = "/a";
    const again = renderHook(() => useDocumentsPanelState("/a"));
    expect(again.result.current.filter).toBe("alpha");
  });
});

describe("the teardown flush (DPN-FR-AREM)", () => {
  it("DPN-FR-AREM: a change still in its pause is written at once, and its timer does not write again", async () => {
    vi.useFakeTimers();
    slots.set("/a", {});
    const { result } = renderHook(() => useDocumentsPanelState("/a"));
    await flush();
    act(() => result.current.setFilter("api"));
    await act(() => flushDocumentsPanelSave());
    expect(saved).toHaveLength(1);
    expect(saved[0].record.documentsPanel).toEqual({ filter: "api", folders: {} });
    await passPause();
    expect(saved).toHaveLength(1);
  });

  it("DPN-FR-AREM: with nothing in its pause, the flush writes nothing", async () => {
    await expect(flushDocumentsPanelSave()).resolves.toBeUndefined();
    expect(saved).toHaveLength(0);
  });
});
