// @vitest-environment jsdom
/**
 * The tasks revision and the backend channels that bump it
 * (`DRP-tasks-panel.md` DRP-FR-05).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

const handlers = new Map<string, (event: { payload: unknown }) => void>();
const unlisten = vi.fn();
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    handlers.set(name, handler);
    return unlisten;
  },
}));

import { TASK_PUBLICATION_CHANGED, TASKS_CHANGED } from "../../events";
import { useTasksRevision } from "./useTasksRevision";

beforeEach(() => {
  handlers.clear();
  unlisten.mockReset();
});
afterEach(cleanup);

describe("useTasksRevision", () => {
  it("DRP-FR-05: a change of a publication store re-lists the tasks", async () => {
    const { result } = renderHook(() => useTasksRevision());
    await waitFor(() => expect(handlers.has(TASK_PUBLICATION_CHANGED)).toBe(true));
    const before = result.current.tasksRevision;

    act(() => handlers.get(TASK_PUBLICATION_CHANGED)!({ payload: { taskId: "d1" } }));
    expect(result.current.tasksRevision).toBe(before + 1);
  });

  it("DRP-FR-05: a tasks change still re-lists, and both subscriptions end on unmount", async () => {
    const { result, unmount } = renderHook(() => useTasksRevision());
    await waitFor(() => expect(handlers.size).toBe(2));
    const before = result.current.tasksRevision;

    act(() => handlers.get(TASKS_CHANGED)!({ payload: null }));
    expect(result.current.tasksRevision).toBe(before + 1);

    unmount();
    expect(unlisten).toHaveBeenCalledTimes(2);
  });
});
