/**
 * SNV-FR-56 / UFM-FR-QNZL / UFM-FR-VOAM: the update from main window is one of
 * the main window's floating overlays, and so is the move dialog.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

import { useAppOverlays } from "./useAppOverlays";
import { otherCommand } from "../test/invokeMocks";
import type { PullOutcome } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) => otherCommand(cmd),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));

afterEach(cleanup);

function shell() {
  const stubs = new Map<PropertyKey, unknown>([
    ["screen", "project"],
    ["projectPath", "/p"],
  ]);
  return new Proxy({} as Parameters<typeof useAppOverlays>[0], {
    get(_target, key) {
      if (!stubs.has(key)) stubs.set(key, vi.fn());
      return stubs.get(key);
    },
  });
}

const diverged = { state: "diverged" } as PullOutcome;

describe("the update from main window among the shell's overlays (SNV-FR-56)", () => {
  it("SNV-FR-56, UFM-FR-VOAM: opening the window closes the open merge-or-rebase dialog, the agents roster and the commit window", async () => {
    const session = shell();
    const { result } = renderHook(() => useAppOverlays(session));
    act(() => result.current.openPullChoice(diverged));
    act(() => result.current.setAgentsRosterOpen(true));
    let window!: Promise<unknown>;
    act(() => {
      window = result.current.openCommitWindow([{ path: "a.md", untracked: false }], []);
    });

    const pressed = vi.fn();
    document.addEventListener("mousedown", pressed);
    act(() => result.current.openUpdateFromMain("/repo-feature"));
    document.removeEventListener("mousedown", pressed);

    expect(result.current.updateFromMain).toBe("/repo-feature");
    expect(result.current.pullChoice).toBeNull();
    expect(result.current.agentsRosterOpen).toBe(false);
    expect(result.current.commitWindow).toBeNull();
    await expect(window).resolves.toBeNull();
    // UFM-FR-VOAM: the search overlay closes, and a pointer press is announced,
    // which closes the chrome dropdowns that keep their open state to themselves.
    expect(session.setSearchOpen).toHaveBeenCalledWith(false);
    expect(pressed).toHaveBeenCalled();
  });

  it("SNV-FR-56, UFM-FR-QNZL: an overlay that opens after it closes the window", () => {
    const { result } = renderHook(() => useAppOverlays(shell()));
    act(() => result.current.openUpdateFromMain("/repo-feature"));

    act(() => result.current.openPullChoice(diverged));

    expect(result.current.updateFromMain).toBeNull();
    expect(result.current.pullChoice).not.toBeNull();
  });
});

describe("the move dialog among the shell's overlays (SNV-FR-PYBG)", () => {
  it("SNV-FR-PYBG, SNV-FR-56: it is one of the overlays, and a move that runs keeps it", () => {
    const { result } = renderHook(() => useAppOverlays(shell()));
    act(() => result.current.openUpdateFromMain("/repo-feature"));
    act(() => result.current.openMove());
    expect(result.current.updateFromMain).toBeNull();
    expect(result.current.moveOpen).toBe(true);
    act(() => result.current.openAbout());
    expect(result.current.moveOpen).toBe(false);

    act(() => result.current.openMove());
    result.current.moveBusy.current = true;
    act(() => result.current.openAbout());
    expect(result.current.moveOpen).toBe(true);
    // The dialog itself ends it.
    act(() => result.current.closeMove());
    expect(result.current.moveOpen).toBe(false);
  });
});
