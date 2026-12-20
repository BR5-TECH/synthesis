/**
 * The view of the Factory region restored per project (`DSH-dashboard.md`
 * DSH-FR-DFDW, `FRG-factory-region.md` FRG-FR-YHJH).
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";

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
let release: (() => void) | null;
let saveFails: boolean;

beforeEach(() => {
  resetLogBufferForTest();
  resetLayoutPreferencesCache();
  layouts = { "/a": { factoryView: { selectedMilestone: "m1", component: "server" } }, "/b": {} };
  current = "/a";
  release = null;
  saveFails = false;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: { prefs?: LayoutPreferences } = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "load_layout_preferences":
        if (release === null) return Promise.resolve(layouts[current]);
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

describe("factoryView", () => {
  it("DSH-FR-DFDW, FRG-FR-YHJH: a value that is not a string reads as unset", () => {
    expect(readFactoryView({})).toEqual({ milestone: null, component: null });
    expect(
      readFactoryView({ factoryView: { selectedMilestone: 3 as unknown as string, component: "x" } }),
    ).toEqual({ milestone: null, component: "x" });
  });

  it("DSH-FR-DFDW, FRG-FR-YHJH: restores the view of the project, and a project change reads the other one", async () => {
    const { result, rerender } = renderHook(({ key }) => useFactoryView(key), { initialProps: { key: "/a" } });
    await waitFor(() => expect(result.current.milestone).toBe("m1"));
    expect(result.current.component).toBe("server");
    current = "/b";
    rerender({ key: "/b" });
    await waitFor(() => expect(result.current.milestone).toBeNull());
    expect(result.current.component).toBeNull();
  });

  it("DSH-FR-DFDW: a selection made before the read lands wins over the read, and is saved", async () => {
    release = () => {};
    const { result } = renderHook(() => useFactoryView("/a"));
    act(() => result.current.selectMilestone("m2"));
    await waitFor(() => expect(release).not.toBeNull());
    act(() => release?.());
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "save_layout_preferences")).toBe(true),
    );
    expect(result.current.milestone).toBe("m2");
    expect(JSON.stringify(invokeMock.mock.calls.filter((c) => c[0] === "save_layout_preferences").pop())).toContain(
      '"selectedMilestone":"m2"',
    );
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
