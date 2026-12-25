/**
 * The view of the Factory region restored per project (`DSH-dashboard.md`
 * DSH-FR-DFDW, `FRG-factory-region.md` FRG-FR-YHJH).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { readFactoryView, useFactoryView } from "./factoryView";
import { resetLayoutPreferencesCache } from "./layoutPreferences";
import { resetLogBufferForTest } from "../logging";
import type { LayoutPreferences } from "../types";

let layouts: Record<string, LayoutPreferences>;
let current: string;
let deferred: boolean;
let release: (() => void) | null;
let saveFails: boolean;

beforeEach(() => {
  resetLogBufferForTest();
  resetLayoutPreferencesCache();
  layouts = {
    "/a": { factoryView: { selectedMilestone: "m1", component: "server" } },
    "/b": { factoryView: { selectedMilestone: "m9", component: "desktop" } },
  };
  current = "/a";
  deferred = false;
  release = null;
  saveFails = false;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: { prefs?: LayoutPreferences } = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "load_layout_preferences":
        if (!deferred) return Promise.resolve(layouts[current]);
        return new Promise((res) => {
          const answer = layouts[current];
          release = () => res(answer);
        });
      case "save_layout_preferences":
        if (saveFails) return Promise.reject(new Error("disk full"));
        layouts[current] = (args as { prefs?: LayoutPreferences }).prefs ?? (args as LayoutPreferences);
        return Promise.resolve();
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
});
// A hook of one test must not stay mounted into the next one.
afterEach(cleanup);

describe("factoryView", () => {
  it("DSH-FR-DFDW, FRG-FR-YHJH: a value that is not a string reads as unset", () => {
    expect(readFactoryView({})).toEqual({ milestone: null, component: null, showDelivered: false, briefFolded: false, briefSetupDismissed: false });
    expect(
      readFactoryView({ factoryView: { selectedMilestone: 3 as unknown as string, component: "x" } }),
    ).toEqual({ milestone: null, component: "x", showDelivered: false, briefFolded: false, briefSetupDismissed: false });
  });

  it("DSH-FR-DFDW, FRG-FR-YHJH: restores the view of the project, and a project change reads the other one", async () => {
    const { result, rerender } = renderHook(({ key }) => useFactoryView(key), { initialProps: { key: "/a" } });
    await waitFor(() => expect(result.current.milestone).toBe("m1"));
    expect(result.current.component).toBe("server");
    current = "/b";
    rerender({ key: "/b" });
    await waitFor(() => expect(result.current.milestone).toBe("m9"));
    expect(result.current.component).toBe("desktop");
  });

  it("DSH-FR-DFDW: a project with no stored view reads no milestone and Program", async () => {
    layouts["/b"] = {};
    current = "/b";
    const { result } = renderHook(() => useFactoryView("/b"));
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "load_layout_preferences")).toBe(true),
    );
    await act(async () => {});
    expect(result.current).toMatchObject({ milestone: null, component: null });
  });

  it("DSH-FR-DFDW, FRG-FR-YHJH: a selection made before the read lands wins over the read for its field alone, and is saved", async () => {
    deferred = true;
    const { result } = renderHook(() => useFactoryView("/a"));
    await waitFor(() => expect(release).not.toBeNull());
    act(() => result.current.selectMilestone("m2"));
    await act(async () => release?.());
    // The stored component still applies, because the author chose no component.
    await waitFor(() => expect(result.current.component).toBe("server"));
    expect(result.current.milestone).toBe("m2");
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "save_layout_preferences")).toBe(true),
    );
    expect(JSON.stringify(invokeMock.mock.calls.filter((c) => c[0] === "save_layout_preferences").pop())).toContain(
      '"selectedMilestone":"m2"',
    );
  });

  it("WQU-FR-ZVNH: the Delivered outside choice is off at first, is saved when it changes, and is restored per project", async () => {
    layouts["/b"] = { factoryView: { showDeliveredOutside: true } };
    const { result, rerender } = renderHook(({ key }) => useFactoryView(key), { initialProps: { key: "/a" } });
    await waitFor(() => expect(result.current.milestone).toBe("m1"));
    expect(result.current.showDelivered).toBe(false);
    act(() => result.current.setShowDelivered(true));
    expect(result.current.showDelivered).toBe(true);
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "save_layout_preferences")).toBe(true),
    );
    // The other fields of the view stay as they were stored.
    const saved = JSON.stringify(invokeMock.mock.calls.filter((c) => c[0] === "save_layout_preferences").pop());
    expect(saved).toContain('"showDeliveredOutside":true');
    expect(saved).toContain('"selectedMilestone":"m1"');
    current = "/b";
    rerender({ key: "/b" });
    await waitFor(() => expect(result.current.showDelivered).toBe(true));
    expect(result.current.milestone).toBeNull();
  });

  it("a failed save keeps the selection on screen and throws nothing", async () => {
    saveFails = true;
    const { result } = renderHook(() => useFactoryView("/a"));
    await waitFor(() => expect(result.current.milestone).toBe("m1"));
    act(() => result.current.selectComponent(null));
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "save_layout_preferences")).toBe(true),
    );
    expect(result.current.component).toBeNull();
  });
});
