import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { makeQueue, makeRun } from "../test/graduationFixtures";
import { useRunRaises } from "./useRunRaises";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const invoked = vi.mocked(invoke);
const listened = vi.mocked(listen);

const merged = (id: string) =>
  makeRun(id, "completed", {
    pullRequest: {
      number: 7,
      url: "https://github.com/acme/platform/pull/7",
      head: "synthesis-work/stream/editor-work",
      base: "main",
      state: "merged",
      stateCheckedAt: "2026-09-06T09:00:00Z",
      createdAt: "2026-09-06T09:00:00Z",
    },
  });

let changed: (runId: string) => void;

beforeEach(() => {
  invoked.mockReset();
  invoked.mockImplementation(async (command: string, args?: unknown) => {
    if (command === "list_graduation_queue") return makeQueue([]);
    if (command === "get_graduation_run") return merged((args as { runId: string }).runId);
    if (command === "append_log_records") return undefined;
    throw new Error(`unexpected command: ${command}`);
  });
  listened.mockReset();
  listened.mockImplementation((async (_event: string, handler: (e: unknown) => void) => {
    changed = (runId) => handler({ payload: { runId, state: "completed" } });
    return () => {};
  }) as never);
});
afterEach(cleanup);

describe("the raises of runs", () => {
  it("NTF-FR-MERG: the runs of one pull request raise its merge once", async () => {
    const raise = vi.fn();
    const root = { current: { projectKey: "p", worktree: "/w" } };
    renderHook(() =>
      useRunRaises({
        projectKey: "p",
        worktree: "/w",
        rootRef: root,
        bumpDrafts: () => {},
        raise,
      }),
    );
    await waitFor(() => expect(listened).toHaveBeenCalled());

    await act(async () => changed("r1"));
    await waitFor(() => expect(raise).toHaveBeenCalledTimes(1));
    await act(async () => changed("r2"));
    await waitFor(() =>
      expect(invoked).toHaveBeenCalledWith("get_graduation_run", { runId: "r2" }),
    );

    expect(raise).toHaveBeenCalledTimes(1);
  });
});
