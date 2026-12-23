import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

import { invoke } from "@tauri-apps/api/core";

import { makeQueue, makeRun } from "../test/graduationFixtures";
import { useRunPullRequestWatch } from "./useRunPullRequestWatch";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
type Heard = (event: { payload: { runId: string; state: string } }) => void;
let heard: Heard | undefined;
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_event: string, handler: Heard) => {
    heard = handler;
    return () => {};
  }),
}));

const invoked = vi.mocked(invoke);
let state: "waiting" | "completed";

const reads = () =>
  invoked.mock.calls.filter(([command]) => command === "watch_run_pull_requests").length;

/** Let the promises of the mocked backend settle. */
const settle = () => act(() => vi.advanceTimersByTimeAsync(0));

beforeEach(() => {
  vi.useFakeTimers();
  state = "waiting";
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    if (command === "list_graduation_queue") return makeQueue([makeRun("r1", state)]);
    if (command === "watch_run_pull_requests" || command === "append_log_records") {
      return undefined;
    }
    throw new Error(`unexpected command: ${command}`);
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const watch = (scheduled: boolean) =>
  renderHook(() =>
    useRunPullRequestWatch({ projectKey: "p", contentRootEpoch: 0, ready: true, scheduled }),
  );

describe("the read of the runs that wait", () => {
  it("GPP-FR-RHWE: reports a run that waits, and reads at once only where no poll is scheduled", async () => {
    for (const [scheduled, held, waits, expected] of [
      [false, "waiting", true, 1],
      [true, "waiting", true, 0],
      [false, "completed", false, 0],
    ] as const) {
      state = held;
      invoked.mockClear();
      const { result } = watch(scheduled);
      await settle();
      expect(result.current, `${scheduled} ${held}`).toBe(waits);
      expect(reads(), `${scheduled} ${held}`).toBe(expected);
      cleanup();
    }
  });

  it("GPP-FR-RHWE: starts to read when a run starts to wait while the project is open", async () => {
    state = "completed";
    watch(false);
    await settle();
    expect(reads()).toBe(0);

    await act(async () => heard?.({ payload: { runId: "r1", state: "waiting" } }));

    expect(reads()).toBe(1);
  });
});
