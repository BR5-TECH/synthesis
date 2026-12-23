import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

import { resetLogBufferForTest } from "../logging";
import {
  REFRESH_INTERVAL_MS,
  markRefreshed,
  refreshIsDue,
  resetDefaultBranchRefreshForTest,
  useDefaultBranchRefresh,
} from "./defaultBranchRefresh";
import { resetToasts, visibleToasts } from "./toasts";
import { otherCommand } from "../test/invokeMocks";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type EventHandler = (ev: { payload: unknown }) => void;
let handlers: [string, EventHandler][] = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: EventHandler) => {
    handlers.push([name, handler]);
    return Promise.resolve(() => {
      handlers = handlers.filter(([, h]) => h !== handler);
    });
  },
}));
const fire = (name: string, payload: unknown) =>
  handlers.filter(([n]) => n === name).forEach(([, h]) => h({ payload }));

let refreshResult: () => Promise<unknown>;
const refreshes = () =>
  invokeMock.mock.calls.filter((c) => c[0] === "refresh_worktrees_and_branches").length;

/** UFM-FR-KWDJ: the reads of the pull requests of the streams. */
const pullRequestReads = () =>
  invokeMock.mock.calls.filter((c) => c[0] === "watch_run_pull_requests").length;

let focused = true;

beforeEach(() => {
  vi.useFakeTimers();
  resetLogBufferForTest();
  resetDefaultBranchRefreshForTest();
  resetToasts();
  handlers = [];
  focused = true;
  vi.spyOn(document, "hasFocus").mockImplementation(() => focused);
  refreshResult = () =>
    Promise.resolve({
      context: { repositoryRoot: "/r", activeWorktreePath: "/r", worktrees: [], branches: [] },
      remoteState: "refreshed",
    });
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "refresh_worktrees_and_branches") return refreshResult();
    return otherCommand(cmd);
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** Let the promise chain of a refresh settle under fake timers. */
const settle = () => act(async () => {
  await vi.advanceTimersByTimeAsync(0);
});

function schedule(props: { enabled?: boolean; projectKey?: string; transferRunning?: boolean } = {}) {
  return renderHook(
    (p: { enabled: boolean; projectKey: string; transferRunning: boolean }) =>
      useDefaultBranchRefresh(p),
    {
      initialProps: {
        enabled: props.enabled ?? true,
        projectKey: props.projectKey ?? "/project",
        transferRunning: props.transferRunning ?? false,
      },
    },
  );
}

describe("the background refresh (UFM-FR-HLFN)", () => {
  it("UFM-FR-HLFN: a project that opens is refreshed once", async () => {
    schedule();
    await settle();
    expect(refreshes()).toBe(1);
  });

  it("UFM-FR-HLFN: focus refreshes only when the last refresh is at least five minutes old", async () => {
    focused = false;
    schedule();
    await settle();
    expect(refreshes()).toBe(1);

    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    await settle();
    expect(refreshes()).toBe(1);

    await act(async () => {
      window.dispatchEvent(new Event("blur"));
      vi.setSystemTime(Date.now() + REFRESH_INTERVAL_MS);
      window.dispatchEvent(new Event("focus"));
    });
    await settle();
    expect(refreshes()).toBe(2);
  });

  it("UFM-FR-HLFN, UFM-FR-KWDJ, UFM-FR-IQFI: every five minutes while the window keeps focus, and not after it loses focus", async () => {
    schedule();
    await settle();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS);
    });
    expect(refreshes()).toBe(2);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS);
    });
    expect(refreshes()).toBe(3);
    expect(pullRequestReads()).toBe(3);

    await act(async () => {
      window.dispatchEvent(new Event("blur"));
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS * 2);
    });
    expect(refreshes()).toBe(3);
    expect(pullRequestReads()).toBe(3);
  });

  it("UFM-FR-IQFI: a project close stops the interval of that project", async () => {
    const hook = schedule();
    await settle();
    hook.unmount();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS * 2);
    });
    expect(refreshes()).toBe(1);
  });

  it("UFM-FR-IQFI: a project switch refreshes the new project and keeps one timer", async () => {
    const hook = schedule();
    await settle();
    hook.rerender({ enabled: true, projectKey: "/other", transferRunning: false });
    await settle();
    expect(refreshes()).toBe(2);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS);
    });
    expect(refreshes()).toBe(3);
  });

  it("UFM-FR-VPTY: no refresh starts while a transfer runs, or outside a repository", async () => {
    schedule({ transferRunning: true });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS);
    });
    expect(refreshes()).toBe(0);
    expect(pullRequestReads()).toBe(0);
    cleanup();

    schedule({ enabled: false });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS);
    });
    expect(refreshes()).toBe(0);
  });

  it("UFM-FR-VPTY: no second refresh starts while one runs", async () => {
    let finish: (value: unknown) => void = () => undefined;
    refreshResult = () => new Promise((resolve) => (finish = resolve));
    schedule();
    await settle();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(REFRESH_INTERVAL_MS);
    });
    expect(refreshes()).toBe(1);
    await act(async () => {
      finish({ context: { repositoryRoot: "/r", activeWorktreePath: "/r", worktrees: [], branches: [] }, remoteState: "refreshed" });
    });
  });

  it("UFM-FR-TNPI, UFM-FR-KWDJ: a refresh that fails shows no toast, and the pull requests are still read", async () => {
    refreshResult = () => Promise.reject(new Error("github_unreachable"));
    schedule();
    await settle();
    expect(refreshes()).toBe(1);
    expect(pullRequestReads()).toBe(1);
    expect(visibleToasts()).toHaveLength(0);
  });

  it("UFM-FR-HLFN: a refresh by any route counts, through `branches changed`", async () => {
    focused = false;
    schedule();
    await settle();
    vi.setSystemTime(Date.now() + REFRESH_INTERVAL_MS - 1000);
    await act(async () => {
      fire("branches-changed", { repositoryRoot: "/r" });
    });
    vi.setSystemTime(Date.now() + 2000);
    expect(refreshIsDue()).toBe(false);
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    await settle();
    expect(refreshes()).toBe(1);
  });

  it("UFM-FR-HLFN: the due rule reads the last refresh", () => {
    expect(refreshIsDue(0)).toBe(true);
    markRefreshed(1000);
    expect(refreshIsDue(1000 + REFRESH_INTERVAL_MS - 1)).toBe(false);
    expect(refreshIsDue(1000 + REFRESH_INTERVAL_MS)).toBe(true);
  });
});

describe("a project switch during a refresh (UFM-FR-IQFI)", () => {
  it("UFM-FR-HLFN, UFM-FR-IQFI: the new project is refreshed at once, and the old refresh does not count for it", async () => {
    const finishers: ((value: unknown) => void)[] = [];
    refreshResult = () => new Promise((resolve) => finishers.push(resolve));
    const hook = schedule();
    await settle();
    expect(refreshes()).toBe(1);

    hook.rerender({ enabled: true, projectKey: "/other", transferRunning: false });
    await settle();
    expect(refreshes()).toBe(2);

    const answer = { context: { repositoryRoot: "/r", activeWorktreePath: "/r", worktrees: [], branches: [] }, remoteState: "refreshed" };
    await act(async () => {
      finishers[0](answer);
    });
    await settle();
    expect(refreshIsDue()).toBe(true);
    await act(async () => {
      finishers[1](answer);
    });
    await settle();
    expect(refreshIsDue()).toBe(false);
  });
});
