import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, renderHook, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { UpdateFromMainControl } from "./UpdateFromMainControl";
import { resetLogBufferForTest } from "../logging";
import { GitTransferProvider, useGitTransferState } from "../hooks/useGitTransfer";
import type { GraduationRun, WorktreeEntry } from "../types";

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

const entry = (behind: number | null, branch = "feature"): WorktreeEntry => ({
  path: "/repo",
  name: "repo",
  branch,
  headShortHash: "abc1234",
  isDetached: false,
  isActive: true,
  isPrimary: true,
  isMissing: false,
  ...(behind === null
    ? {}
    : { defaultGap: { defaultBranch: "main", defaultRef: "origin/main", behind } }),
});

let active: WorktreeEntry;
let runs: GraduationRun[];

beforeEach(() => {
  resetLogBufferForTest();
  handlers = [];
  active = entry(12);
  runs = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "get_active_worktree") return Promise.resolve(active);
    if (cmd === "list_graduation_queue") return Promise.resolve({ projectKey: "p", runs });
    if (cmd === "get_upstream_sync_state")
      return Promise.resolve({ hasRemote: true, hasUpstream: true, ahead: 0, behind: 0 });
    if (cmd === "append_log_records") return Promise.resolve();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

afterEach(cleanup);

function renderControl(inRepository = true) {
  const onOpen = vi.fn();
  const onOpenRun = vi.fn();
  render(<UpdateFromMainControl inRepository={inRepository} onOpen={onOpen} onOpenRun={onOpenRun} />);
  return { onOpen, onOpenRun };
}

describe("the update from main control (UFM)", () => {
  it("UFM-FR-LKPW, UFM-FR-KEDX: the label is `<default> +N` and the tooltip names the ref, the count and the branch", async () => {
    renderControl();
    const control = await screen.findByTestId("update-from-main-control");
    expect(control.textContent).toBe("main +12");
    expect(control.querySelector("svg")).not.toBeNull();
    expect(control).toHaveAccessibleName(
      "origin/main has 12 commits that feature does not have. Update from main…",
    );
    expect(control).toHaveAttribute("data-state", "ready");
  });

  it("UFM-FR-QCSR: the control goes away at zero and with no gap", async () => {
    renderControl();
    expect(await screen.findByTestId("update-from-main-control")).toHaveTextContent("main +12");
    active = entry(0);
    await act(async () => fire("branches-changed", { repositoryRoot: "/repo" }));
    await waitFor(() => expect(screen.queryByTestId("update-from-main-control")).toBeNull());

    active = entry(5);
    await act(async () => fire("branches-changed", { repositoryRoot: "/repo" }));
    expect(await screen.findByTestId("update-from-main-control")).toHaveTextContent("main +5");
    active = entry(null);
    await act(async () => fire("branches-changed", { repositoryRoot: "/repo" }));
    await waitFor(() => expect(screen.queryByTestId("update-from-main-control")).toBeNull());
  });

  it("UFM-FR-QCSR: outside a repository the control reads nothing and is absent", () => {
    renderControl(false);
    expect(screen.queryByTestId("update-from-main-control")).toBeNull();
    expect(invokeMock.mock.calls.some((c) => c[0] === "get_active_worktree")).toBe(false);
  });

  it("UFM-FR-LKPW: one commit is named in the singular", async () => {
    active = entry(1);
    renderControl();
    const control = await screen.findByTestId("update-from-main-control");
    expect(control).toHaveAccessibleName(
      "origin/main has 1 commit that feature does not have. Update from main…",
    );
  });

  it("UFM-FR-ZTWU: the control is busy while its own update runs, and stays ready for an update of another worktree", async () => {
    let settle!: (value: unknown) => void;
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "update_from_default_branch") return new Promise((resolve) => (settle = resolve));
      return base(cmd, args);
    });
    const { result } = renderHook(() => useGitTransferState({ enabled: true }));
    const Wrapped = () => (
      <GitTransferProvider value={result.current}>
        <UpdateFromMainControl inRepository onOpen={() => {}} onOpenRun={() => {}} />
      </GitTransferProvider>
    );
    const view = render(<Wrapped />);
    expect(await screen.findByTestId("update-from-main-control")).toHaveAttribute("data-state", "ready");

    let call!: Promise<unknown>;
    await act(async () => {
      call = result.current.updateFromDefaultBranch("/elsewhere", "merge", "a", "b");
    });
    view.rerender(<Wrapped />);
    const control = screen.getByTestId("update-from-main-control");
    expect(control).toHaveAttribute("data-state", "ready");
    expect(control).toBeDisabled();
    await act(async () => {
      settle({ state: "merged", updatedPaths: [] });
      await call;
    });

    await act(async () => {
      call = result.current.updateFromDefaultBranch("/repo", "merge", "a", "b");
    });
    view.rerender(<Wrapped />);
    expect(screen.getByTestId("update-from-main-control")).toHaveAttribute("data-state", "busy");
    expect(screen.getByTestId("update-from-main-control")).toHaveAttribute("aria-busy", "true");
    await act(async () => {
      settle({ state: "merged", updatedPaths: [] });
      await call;
    });
  });

  it("UFM-FR-HKPL: the count is read again when a transfer ends", async () => {
    renderControl();
    expect(await screen.findByTestId("update-from-main-control")).toHaveTextContent("main +12");
    await act(async () => fire("git-output-line", { operation: "pull", line: "Pulling" }));
    active = entry(7);
    await act(async () => fire("git-operation-finished", { operation: "pull", ok: true }));
    await waitFor(() =>
      expect(screen.getByTestId("update-from-main-control")).toHaveTextContent("main +7"),
    );
  });

  it("UFM-FR-VOAM: activating the control opens the window for the active worktree", async () => {
    const { onOpen } = renderControl();
    await userEvent.click(await screen.findByTestId("update-from-main-control"));
    expect(onOpen).toHaveBeenCalledWith("/repo");
  });

  it("UFM-FR-HKPL: the count is read again on `branches changed` and on `worktree context changed`", async () => {
    renderControl();
    expect(await screen.findByTestId("update-from-main-control")).toHaveTextContent("main +12");
    active = entry(3);
    await act(async () => fire("branches-changed", { repositoryRoot: "/repo" }));
    await waitFor(() =>
      expect(screen.getByTestId("update-from-main-control")).toHaveTextContent("main +3"),
    );
    active = entry(0);
    await act(async () =>
      fire("worktree-context-changed", { activeWorktreePath: "/repo", isDetached: false }),
    );
    await waitFor(() => expect(screen.queryByTestId("update-from-main-control")).toBeNull());
  });

  it("UFM-FR-ZTWU: while a transfer runs the control is not activatable", async () => {
    const { onOpen } = renderControl();
    const control = await screen.findByTestId("update-from-main-control");
    await act(async () => fire("git-output-line", { operation: "pull", line: "Pulling" }));
    await waitFor(() => expect(control).toBeDisabled());
    await userEvent.click(control);
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("UFM-FR-HQAM: while a run updates the branch, the control reads `Updating from main…` and opens the run", async () => {
    active = entry(0);
    runs = [
      {
        id: "run-1",
        state: "running",
        merge: { pull: { branch: "feature", upstream: "origin/main", source: "default_branch", worktreePath: "/repo", strategy: "merge" } },
      } as unknown as GraduationRun,
    ];
    const { onOpenRun } = renderControl();
    const control = await screen.findByTestId("update-from-main-control");
    expect(control).toHaveTextContent("Updating from main…");
    await userEvent.click(control);
    expect(onOpenRun).toHaveBeenCalledWith("run-1");
  });

  it("UFM-FR-HQAM: a run from the upstream, or one that ended, is no update run", async () => {
    runs = [
      {
        id: "run-1",
        state: "running",
        merge: { pull: { branch: "feature", upstream: "origin/feature", worktreePath: "/repo", strategy: "merge" } },
      },
      {
        id: "run-2",
        state: "completed",
        merge: { pull: { branch: "feature", upstream: "origin/main", source: "default_branch", worktreePath: "/repo", strategy: "merge" } },
      },
    ] as unknown as GraduationRun[];
    renderControl();
    const control = await screen.findByTestId("update-from-main-control");
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "list_graduation_queue")).toBe(true),
    );
    await act(async () => fire("graduation-run-changed", { runId: "run-2", state: "completed" }));
    expect(control).toHaveAttribute("data-state", "ready");
    expect(control).toHaveTextContent("main +12");
  });

  it("UFM-FR-HQAM: the control follows a run that starts and ends", async () => {
    renderControl();
    expect(await screen.findByTestId("update-from-main-control")).toHaveAttribute("data-state", "ready");
    runs = [
      {
        id: "run-3",
        state: "queued",
        merge: { pull: { branch: "feature", upstream: "origin/main", source: "default_branch", worktreePath: "/repo", strategy: "merge" } },
      } as unknown as GraduationRun,
    ];
    await act(async () => fire("graduation-run-changed", { runId: "run-3", state: "queued" }));
    await waitFor(() =>
      expect(screen.getByTestId("update-from-main-control")).toHaveAttribute("data-state", "updating"),
    );
    runs = [];
    await act(async () => fire("graduation-run-changed", { runId: "run-3", state: "completed" }));
    await waitFor(() =>
      expect(screen.getByTestId("update-from-main-control")).toHaveAttribute("data-state", "ready"),
    );
  });
});
