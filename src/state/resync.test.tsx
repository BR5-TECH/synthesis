import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const bus = vi.hoisted(() => ({
  handlers: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, handler: (event: { payload: unknown }) => void) => {
    bus.handlers.set(event, handler);
    return Promise.resolve(() => bus.handlers.delete(event));
  },
}));

import { setWindowProjectId } from "../api/invoke";
import { resetLogBufferForTest } from "../logging";
import { alsoAfterResync, onContinue, onResync, resetResyncForTest, useResyncEpoch, useReturnEpoch } from "./resync";

const PROJECT = "remote://b01d/home/me/acme";
const back = (projectId: string) =>
  act(() => bus.handlers.get("project-resynced")?.({ payload: { projectId } }));

beforeEach(() => {
  resetResyncForTest();
  resetLogBufferForTest();
  bus.handlers.clear();
  setWindowProjectId(PROJECT);
});
afterEach(() => {
  cleanup();
  setWindowProjectId(null);
  resetLogBufferForTest();
});

describe("the return of a lost connection", () => {
  it("RNC-FR-SYNC, RNU-FR-BACK: each view of this project reads again, until it ends", async () => {
    const { result, unmount } = renderHook(() => useResyncEpoch());
    const store = vi.fn();
    const event = vi.fn();
    const stopListening = vi.fn();
    const endStore = onResync(store);
    const endEvent = await alsoAfterResync(Promise.resolve(stopListening), event);

    back("remote://b01d/home/me/other");
    expect(result.current).toBe(0);

    back(PROJECT);
    expect(result.current).toBe(1);
    expect(store).toHaveBeenCalledTimes(1);
    expect(event).toHaveBeenCalledTimes(1);

    endStore();
    endEvent();
    expect(stopListening).toHaveBeenCalledTimes(1);
    back(PROJECT);
    expect(result.current).toBe(2);
    expect(store).toHaveBeenCalledTimes(1);
    expect(event).toHaveBeenCalledTimes(1);

    unmount();
    await waitFor(() => expect(bus.handlers.size).toBe(0));
  });

  it("RNU-FR-CNTN, RNC-FR-HMQE: after a return that missed nothing, no view reads again", () => {
    const { result } = renderHook(() => [useResyncEpoch(), useReturnEpoch()]);
    const [store, attach] = [vi.fn(), vi.fn()];
    onResync(store);
    onContinue(attach);
    act(() => bus.handlers.get("project-continued")?.({ payload: { projectId: PROJECT } }));
    expect(result.current).toEqual([0, 1]);
    expect(attach).toHaveBeenCalledTimes(1);
    expect(store).not.toHaveBeenCalled();

    back(PROJECT);
    expect(result.current).toEqual([1, 2]);
    expect(attach).toHaveBeenCalledTimes(1);
    expect(store).toHaveBeenCalledTimes(1);
  });
});
