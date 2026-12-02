import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { cleanup, render, renderHook, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { UpdateFromMainWindow } from "./UpdateFromMainWindow";
import { GitTransferProvider, useGitTransferState } from "../hooks/useGitTransfer";
import { resetLogBufferForTest } from "../logging";
import { resetDefaultBranchRefreshForTest } from "../state/defaultBranchRefresh";
import { resetToasts, visibleToasts } from "../state/toasts";
import type { DefaultBranchUpdate, PullReconcileOutcome, RefreshOutcome } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => undefined),
}));

const LOCAL = "1".repeat(40);
const TIP = "2".repeat(40);

const commits = (n: number) =>
  Array.from({ length: n }, (_, i) => ({
    revision: `${i}`.padStart(40, "a"),
    summary: `commit ${i}`,
    author: "Ann",
    committedAt: "2026-12-01T00:00:00Z",
  }));

const read = (overrides: Partial<DefaultBranchUpdate> = {}): DefaultBranchUpdate => ({
  worktreePath: "/repo-feature",
  branch: "feature",
  defaultBranch: "main",
  defaultRef: "origin/main",
  localTip: LOCAL,
  defaultTip: TIP,
  ahead: 3,
  behind: 2,
  missingCommits: commits(2),
  hasUpstream: true,
  rebaseAllowed: true,
  ...overrides,
});

const refreshed = (remoteState: RefreshOutcome["remoteState"]): RefreshOutcome => ({
  context: { repositoryRoot: "/repo", activeWorktreePath: "/repo", worktrees: [], branches: [] },
  remoteState,
});

let update: DefaultBranchUpdate | Error;
let refresh: RefreshOutcome | Error;
let outcome: PullReconcileOutcome;

beforeEach(() => {
  resetLogBufferForTest();
  resetDefaultBranchRefreshForTest();
  resetToasts();
  update = read();
  refresh = refreshed("refreshed");
  outcome = { state: "merged", commit: "c".repeat(40), updatedPaths: [] };
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "refresh_worktrees_and_branches")
      return refresh instanceof Error ? Promise.reject(refresh) : Promise.resolve(refresh);
    if (cmd === "get_default_branch_update")
      return update instanceof Error ? Promise.reject(update) : Promise.resolve(update);
    if (cmd === "update_from_default_branch") return Promise.resolve(outcome);
    if (cmd === "get_upstream_sync_state")
      return Promise.resolve({ hasRemote: true, hasUpstream: true, ahead: 0, behind: 0 });
    if (cmd === "append_log_records") return Promise.resolve();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

afterEach(cleanup);

function renderWindow() {
  const onClose = vi.fn();
  const onOpenRun = vi.fn();
  render(<UpdateFromMainWindow worktreePath="/repo-feature" onClose={onClose} onOpenRun={onOpenRun} />);
  return { onClose, onOpenRun };
}

const commands = () => invokeMock.mock.calls.map((c) => c[0] as string).filter((c) => c !== "append_log_records");

describe("the update from main window (UFM)", () => {
  it("UFM-FR-QQEU: it refreshes, then reads for its worktree, and is busy until both return", async () => {
    renderWindow();
    expect(screen.getByTestId("update-from-main-busy")).toBeInTheDocument();
    expect(screen.queryByTestId("update-from-main-merge")).toBeNull();
    await screen.findByTestId("update-from-main-merge");
    const order = commands().filter((c) => c !== "get_upstream_sync_state");
    expect(order).toEqual(["refresh_worktrees_and_branches", "get_default_branch_update"]);
    expect(invokeMock).toHaveBeenCalledWith("get_default_branch_update", { worktreePath: "/repo-feature" });
  });

  it("UFM-FR-YNZO: a remote that was not reached does not stop the window, and one line says so", async () => {
    refresh = refreshed("failed");
    renderWindow();
    expect(await screen.findByTestId("update-from-main-offline")).toHaveTextContent(
      "The remote was not reached. The commits are as of the last fetch.",
    );
    expect(screen.getByTestId("update-from-main-merge")).toBeEnabled();
  });

  it("UFM-FR-YNZO: a refresh that is rejected still reads the local refs", async () => {
    refresh = new Error("not a git repository");
    renderWindow();
    expect(await screen.findByTestId("update-from-main-offline")).toBeInTheDocument();
    expect(screen.getByTestId("update-from-main-merge")).toBeInTheDocument();
  });

  it("UFM-FR-CPLG, UFM-FR-NOJN: the title, the ref with its short tip, both counts, and the three actions", async () => {
    renderWindow();
    await screen.findByTestId("update-from-main-merge");
    expect(screen.getByRole("dialog")).toHaveAccessibleName("Update feature from main");
    expect(screen.getByTestId("update-from-main-summary")).toHaveTextContent(
      "origin/main at 2222222 · 2 commits to bring in · feature holds 3 commits of its own",
    );
    expect(screen.getByRole("button", { name: "Merge main into branch" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Rebase branch onto main" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
  });

  it("UFM-FR-MUKI: the commits are listed with id, first line and author, and the rest are counted", async () => {
    update = read({ behind: 52, missingCommits: commits(50) });
    renderWindow();
    const list = await screen.findByTestId("update-from-main-commits");
    const items = list.querySelectorAll("li");
    expect(items).toHaveLength(51);
    expect(items[0]).toHaveTextContent("aaaaaaa");
    expect(items[0]).toHaveTextContent("commit 0");
    expect(items[0]).toHaveTextContent("Ann");
    expect(items[50]).toHaveTextContent("and 2 more");
  });

  it("UFM-FR-NOJN: Cancel closes and invokes nothing", async () => {
    const { onClose } = renderWindow();
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
    expect(commands()).not.toContain("update_from_default_branch");
  });

  it("UFM-FR-NOJN: a branch that is up to date offers Close alone", async () => {
    update = read({ behind: 0, missingCommits: [] });
    renderWindow();
    await screen.findByTestId("update-from-main-summary");
    const close = screen.getByTestId("update-from-main-close");
    expect(screen.getByTestId("update-from-main-summary")).toHaveTextContent(
      "feature is up to date with origin/main.",
    );
    expect(screen.queryByTestId("update-from-main-merge")).toBeNull();
    expect(screen.queryByTestId("update-from-main-rebase")).toBeNull();
    await waitFor(() => expect(close).toHaveFocus());
  });

  it("UFM-FR-MSYC: with rebase not allowed, Rebase is disabled and a line says why", async () => {
    update = read({ rebaseAllowed: false });
    renderWindow();
    const rebase = await screen.findByTestId("update-from-main-rebase");
    expect(rebase).toBeDisabled();
    expect(screen.getByTestId("update-from-main-rebase-reason")).toHaveTextContent(
      "A rebase would rewrite commits that are already on the remote. Merge keeps them.",
    );
    expect(rebase).toHaveAccessibleDescription(
      "A rebase would rewrite commits that are already on the remote. Merge keeps them.",
    );
  });

  it("UFM-FR-RODI: focus is on Merge for a branch with an upstream", async () => {
    renderWindow();
    await waitFor(() => expect(screen.getByTestId("update-from-main-merge")).toHaveFocus());
  });

  it("UFM-FR-RODI: focus is on Rebase for a branch with no upstream", async () => {
    update = read({ hasUpstream: false });
    renderWindow();
    await waitFor(() => expect(screen.getByTestId("update-from-main-rebase")).toHaveFocus());
  });

  it("UFM-FR-XZUK: an update invokes no switching operation", async () => {
    renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    const switching = ["activate_worktree", "check_out_branch_in_active_worktree", "create_worktree"];
    expect(commands().filter((c) => switching.includes(c))).toEqual([]);
  });

  it("UFM-FR-TSTV, UFM-FR-TJBK, NTF-FR-UPZA: Merge updates at the shown tips, closes, and shows an Info toast", async () => {
    const { onClose } = renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    expect(onClose).toHaveBeenCalled();
    expect(invokeMock).toHaveBeenCalledWith("update_from_default_branch", {
      worktreePath: "/repo-feature",
      strategy: "merge",
      localTip: LOCAL,
      defaultTip: TIP,
    });
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    const toast = visibleToasts()[0];
    expect(toast.key).toBe("update-from-main-result");
    expect(toast.level).toBe("Info");
    expect(toast.title).toBe("Branch updated");
    expect(toast.body).toBe("Merged main into feature.");
  });

  it("UFM-FR-TSTV, NTF-FR-UPZA: a rebase names the strategy in its toast", async () => {
    outcome = { state: "rebased", commit: "c".repeat(40), updatedPaths: [] };
    renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-rebase"));
    expect(invokeMock).toHaveBeenCalledWith(
      "update_from_default_branch",
      expect.objectContaining({ strategy: "rebase" }),
    );
    await waitFor(() => expect(visibleToasts()[0]?.body).toBe("Rebased feature onto main."));
  });

  it("NTF-FR-UPZA: a hand-off to a run shows an Info toast with the link to the run", async () => {
    outcome = { state: "handed_to_run", updatedPaths: [], runId: "run-9", runTitle: "Update feature from main" };
    const { onOpenRun } = renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    const toast = visibleToasts()[0];
    expect(toast.title).toBe("Update needs reconciliation");
    expect(toast.body).toContain("Update feature from main");
    expect(toast.link?.label).toBe("Open in Runs…");
    toast.link?.onActivate();
    expect(onOpenRun).toHaveBeenCalledWith("run-9");
  });

  it("NTF-FR-UHHJ: a refused update shows an Error toast that names the cause", async () => {
    outcome = { state: "refused", error: "pull_tips_moved", updatedPaths: [] };
    renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    const toast = visibleToasts()[0];
    expect(toast.level).toBe("Error");
    expect(toast.title).toBe("Update failed");
    expect(toast.body).toBe("The branch or main moved since the update was shown. Open the update again.");
  });

  it("UFM-FR-QQEU: a read that is refused says why inside the window and offers Close", async () => {
    update = new Error("worktree_missing");
    renderWindow();
    expect(await screen.findByTestId("update-from-main-error")).toHaveTextContent(
      "The folder of that worktree is gone.",
    );
    expect(screen.getByTestId("update-from-main-close")).toBeInTheDocument();
  });

  it("UFM-FR-QNZL: Escape dismisses the window", async () => {
    const { onClose } = renderWindow();
    await screen.findByTestId("update-from-main-merge");
    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalled();
  });

  it("UFM-FR-QQEU: the window stays busy until the read returns, after the refresh did", async () => {
    let answer!: (value: DefaultBranchUpdate) => void;
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "get_default_branch_update") return new Promise((resolve) => (answer = resolve));
      return base(cmd, args);
    });
    renderWindow();
    await waitFor(() =>
      expect(commands()).toContain("get_default_branch_update"),
    );
    expect(screen.getByTestId("update-from-main-busy")).toBeInTheDocument();
    expect(screen.queryByTestId("update-from-main-merge")).toBeNull();
    answer(read());
    expect(await screen.findByTestId("update-from-main-merge")).toBeInTheDocument();
    expect(screen.queryByTestId("update-from-main-busy")).toBeNull();
  });

  it("UFM-FR-QNZL: the close control dismisses the window", async () => {
    const { onClose } = renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-dismiss"));
    expect(onClose).toHaveBeenCalled();
    expect(screen.getByTestId("update-from-main-dismiss")).toHaveAccessibleName("Close");
  });

  it("UFM-FR-QNZL: focus stays inside the window", async () => {
    renderWindow();
    const merge = await screen.findByTestId("update-from-main-merge");
    await waitFor(() => expect(merge).toHaveFocus());
    const dialog = screen.getByTestId("update-from-main-window");
    for (let i = 0; i < 6; i += 1) {
      await userEvent.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
  });

  it("UFM-FR-TSTV, GIT-FR-QMYB: while a transfer runs, Merge and Rebase are not available", async () => {
    const { result } = renderHook(() => useGitTransferState({ enabled: true }));
    render(
      <GitTransferProvider value={{ ...result.current, running: true, operation: "pull" }}>
        <UpdateFromMainWindow worktreePath="/repo-feature" onClose={() => {}} onOpenRun={() => {}} />
      </GitTransferProvider>,
    );
    expect(await screen.findByTestId("update-from-main-merge")).toBeDisabled();
    expect(screen.getByTestId("update-from-main-rebase")).toBeDisabled();
  });

  it("UFM-FR-TJBK, NTF-FR-UHHJ: an update refused as busy shows an Error toast that says a transfer runs", async () => {
    const { result } = renderHook(() => useGitTransferState({ enabled: true }));
    const busy = {
      ...result.current,
      updateFromDefaultBranch: async () => ({ ok: false as const, cause: "busy" as const }),
    };
    render(
      <GitTransferProvider value={busy}>
        <UpdateFromMainWindow worktreePath="/repo-feature" onClose={() => {}} onOpenRun={() => {}} />
      </GitTransferProvider>,
    );
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0].level).toBe("Error");
    expect(visibleToasts()[0].body).toBe(
      "A push, a pull or an update is already running. Wait for it to end, then try again.",
    );
  });

  it("UFM-FR-TJBK, NTF-FR-UHHJ: an update that is rejected shows an Error toast", async () => {
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "update_from_default_branch") return Promise.reject(new Error("boom"));
      return base(cmd, args);
    });
    renderWindow();
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0].level).toBe("Error");
    expect(visibleToasts()[0].title).toBe("Update failed");
    expect(visibleToasts()[0].body).toBe("The update did not run: boom");
    expect(visibleToasts()[0].address).toBeNull();
  });

  it("UFM-FR-TJBK: the toast shows after the window is gone", async () => {
    let finish!: (value: PullReconcileOutcome) => void;
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "update_from_default_branch") return new Promise((resolve) => (finish = resolve));
      return base(cmd, args);
    });
    function Host() {
      const [open, setOpen] = useState(true);
      return open ? (
        <UpdateFromMainWindow worktreePath="/repo-feature" onClose={() => setOpen(false)} onOpenRun={() => {}} />
      ) : null;
    }
    render(<Host />);
    await userEvent.click(await screen.findByTestId("update-from-main-merge"));
    await waitFor(() => expect(screen.queryByTestId("update-from-main-window")).toBeNull());
    finish({ state: "merged", commit: "c".repeat(40), updatedPaths: [] });
    await waitFor(() => expect(visibleToasts()[0]?.title).toBe("Branch updated"));
  });
});
