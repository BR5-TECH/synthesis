// @vitest-environment jsdom
/** The view of the Dashboard that is restored per project. */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

let stored: Record<string, unknown> | null = null;
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args: { preferences?: Record<string, unknown> } = {}) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "load_layout_preferences") return Promise.resolve(stored);
    if (cmd === "save_layout_preferences") {
      stored = structuredClone(args.preferences ?? null);
      return Promise.resolve();
    }
    return Promise.reject(new Error(`unexpected ${cmd}`));
  },
}));

import { readDashboardView, readSide, resetDashboardViewForTest, savedSide, useDashboardView, type SideThing } from "./dashboardView";
import { resetLayoutPreferencesCache } from "./layoutPreferences";

const open = () => renderHook(() => useDashboardView("/p")).result;
/** The application starts again: only the stored record is left. */
function restart() {
  cleanup();
  resetDashboardViewForTest();
  resetLayoutPreferencesCache();
  return open();
}

beforeEach(() => {
  cleanup();
  stored = null;
  resetDashboardViewForTest();
  resetLayoutPreferencesCache();
});

describe("the view of the Dashboard", () => {
  it("DSD-FR-PXZR, DSD-FR-ZBAK, WQU-FR-PBWO, DSH-FR-LQRT, PRL-FR-TVLZ: it starts with a closed side, and a restart brings each choice back", async () => {
    const view = open();
    await waitFor(() => expect(view.current.ready).toBe(true));
    expect(view.current).toMatchObject({ side: null, queueView: "who", component: null, cutAt: null });
    act(() => {
      view.current.openSide({ kind: "document", path: "docs/HLD.md", hunkId: "h1" });
      view.current.setSideShare(0.5);
      view.current.setQueueView("order");
      view.current.selectComponent("server");
      view.current.setCut("2026-12-26T10:00:00Z");
    });
    await waitFor(() => expect(JSON.stringify(stored)).toContain("2026-12-26T10:00:00Z"));
    const again = restart();
    await waitFor(() => expect(again.current.ready).toBe(true));
    expect(again.current).toMatchObject({
      side: { kind: "document", path: "docs/HLD.md" },
      sideShare: 0.5,
      queueView: "order",
      component: "server",
      cutAt: "2026-12-26T10:00:00Z",
    });
  });

  it("DSD-FR-FQJN: Back returns to the things that were opened since the side opened, and the same thing adds no step", async () => {
    const view = open();
    const show = (thing: SideThing) => act(() => view.current.openSide(thing));
    show({ kind: "milestone", itemId: "m1" });
    show({ kind: "run", runId: "r1", view: "run" });
    show({ kind: "run", runId: "r1", view: "failure" });
    act(() => view.current.goBack());
    expect(view.current.side).toEqual({ kind: "milestone", itemId: "m1" });
    expect(view.current.back).toEqual([]);
    show({ kind: "waits" });
    act(() => view.current.closeSide());
    expect(view.current).toMatchObject({ side: null, back: [] });
    await waitFor(() => expect(view.current.ready).toBe(true));
  });

  it("DSD-FR-ZBAK, CFP-FR-OJZC: the conflicts in the side are stored with no id, and read back", () => {
    const stored = savedSide({ kind: "conflicts" });
    expect(stored).toEqual({ kind: "conflicts", id: null });
    expect(readSide(stored)).toEqual({ kind: "conflicts" });
  });

  it.each<SideThing>([
    { kind: "proposal", discussionId: "floor-1", proposalId: "pp-1" },
    { kind: "follow_up", runId: "run 7", followUpId: "f1" },
    { kind: "drift", checkId: "dc1" },
    { kind: "queue" },
    { kind: "features" },
  ])("DSD-FR-CBFB, DSD-FR-ZBAK, DPR-FR-VDGK, DPR-FR-OZTN, DRV-FR-EFCV: a $kind is stored with its ids, and read back", (thing) => {
    expect(readSide(savedSide(thing))).toEqual(thing);
  });

  it("DSD-FR-ZBAK: a stored value that this build does not know reads as unset", () => {
    const view = readDashboardView({ side: { kind: "chart", id: "x" }, sideShare: 9, queueView: "grid" } as never);
    expect(view).toMatchObject({ side: null, sideShare: 0.62, queueView: "who" });
  });
});
