/**
 * SNV-FR-KYRO: the native menu's Save and Find items follow the focused
 * project window only (`../../../specifications/ui/SNV-shell-navigation.md`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

const api = vi.hoisted(() => ({
  setSaveMenuState: vi.fn(async (_save: boolean, _saveAll: boolean) => {}),
  setFindMenuState: vi.fn(async (_find: boolean, _findReplace: boolean) => {}),
}));
vi.mock("../../api", () => api);
vi.mock("../../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn() }));

import { logWarn } from "../../logging";
import {
  closeSurfaceDocument,
  openSurfaceDocument,
  resetSurfaceDocumentForTest,
} from "../../state/surfaceDocument";
import { useMenuStatePush, type MenuState } from "./useMenuStatePush";

const IDLE: MenuState = { save: false, saveAll: false, find: false, findReplace: false };
const EDITOR: MenuState = { save: true, saveAll: true, find: true, findReplace: true };

let hasFocus: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
  resetSurfaceDocumentForTest();
  api.setSaveMenuState.mockClear();
  api.setFindMenuState.mockClear();
  vi.mocked(logWarn).mockClear();
  hasFocus = vi.spyOn(document, "hasFocus").mockReturnValue(false);
});

afterEach(() => {
  // Each mounted hook listens on the shared window, so none may outlive its test.
  cleanup();
  hasFocus.mockRestore();
});

describe("useMenuStatePush (SNV-FR-KYRO)", () => {
  it("SNV-FR-KYRO, SNV-FR-43: a window that has not lost focus pushes its state on mount and on each change", () => {
    const { rerender } = renderHook((s: MenuState) => useMenuStatePush(s), {
      initialProps: IDLE,
    });
    expect(api.setSaveMenuState).toHaveBeenLastCalledWith(false, false);
    expect(api.setFindMenuState).toHaveBeenLastCalledWith(false, false);

    rerender({ ...IDLE, find: true });
    expect(api.setFindMenuState).toHaveBeenLastCalledWith(true, false);
    // Save did not change, so it is not pushed again.
    expect(api.setSaveMenuState).toHaveBeenCalledTimes(1);
  });

  it("SDV-FR-CWGF: an open document view enables Find alone, over each tab", () => {
    for (const tab of [IDLE, EDITOR]) {
      const { unmount } = renderHook(() => useMenuStatePush(tab));
      act(() =>
        openSurfaceDocument({ surfaceId: "s", componentId: "root", title: "T", source: "x" }, null),
      );
      expect(api.setFindMenuState).toHaveBeenLastCalledWith(true, false);
      act(() => closeSurfaceDocument("close"));
      expect(api.setFindMenuState).toHaveBeenLastCalledWith(tab.find, tab.findReplace);
      unmount();
    }
  });

  it("SNV-FR-KYRO: a window without focus changes none of the items", () => {
    const { rerender } = renderHook((s: MenuState) => useMenuStatePush(s), {
      initialProps: IDLE,
    });
    api.setSaveMenuState.mockClear();
    api.setFindMenuState.mockClear();

    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    rerender(EDITOR);
    expect(api.setSaveMenuState).not.toHaveBeenCalled();
    expect(api.setFindMenuState).not.toHaveBeenCalled();
  });

  it("SNV-FR-KYRO: the window pushes its current state again when it gains focus", () => {
    const { rerender } = renderHook((s: MenuState) => useMenuStatePush(s), {
      initialProps: IDLE,
    });
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    rerender(EDITOR);
    api.setSaveMenuState.mockClear();
    api.setFindMenuState.mockClear();

    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(api.setSaveMenuState).toHaveBeenCalledWith(true, true);
    expect(api.setFindMenuState).toHaveBeenCalledWith(true, true);

    // Focused again, so a change is pushed as it happens.
    rerender({ ...EDITOR, findReplace: false });
    expect(api.setFindMenuState).toHaveBeenLastCalledWith(true, false);
  });

  it("SNV-FR-KYRO: a blur that the document still reports as focused does not hold the push", () => {
    hasFocus.mockReturnValue(true);
    const { rerender } = renderHook((s: MenuState) => useMenuStatePush(s), {
      initialProps: IDLE,
    });
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    rerender(EDITOR);
    expect(api.setFindMenuState).toHaveBeenLastCalledWith(true, true);
  });

  it("SNV-FR-KYRO: a push the backend refuses is logged and does not throw", async () => {
    api.setFindMenuState.mockRejectedValueOnce(new Error("no menu"));
    renderHook(() => useMenuStatePush(IDLE));
    await vi.waitFor(() =>
      expect(logWarn).toHaveBeenCalledWith(["frontend"], "find menu state push failed", {
        error: "Error: no menu",
      }),
    );
  });

  it("SNV-FR-KYRO: an unmounted window no longer answers focus", () => {
    const { unmount } = renderHook(() => useMenuStatePush(EDITOR));
    unmount();
    api.setFindMenuState.mockClear();
    window.dispatchEvent(new Event("focus"));
    expect(api.setFindMenuState).not.toHaveBeenCalled();
  });
});
