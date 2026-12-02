import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { WorktreeSelector, type SwitchOutcome } from "./WorktreeSelector";
import { resetLogBufferForTest } from "../logging";
import type { DefaultBranchGap, GraduationRun, WorktreeContext } from "../types";
import { ACTIVE, REPO, defaultWorktreeContext, wt } from "../test/worktreeFixtures";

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

const gap = (behind: number): DefaultBranchGap => ({
  defaultBranch: "main",
  defaultRef: "origin/main",
  behind,
});

const LINKED_FEATURE = "/dev/acme-platform-billing";

let context: WorktreeContext;
let runs: GraduationRun[];
const onSwitch = vi.fn(async (): Promise<SwitchOutcome> => ({ ok: true }));

beforeEach(() => {
  resetLogBufferForTest();
  handlers = [];
  runs = [];
  const base = defaultWorktreeContext();
  context = {
    ...base,
    worktrees: [
      { ...ACTIVE, defaultGap: gap(12) },
      wt({ path: "/dev/acme-platform-main", branch: "main" }),
      wt({ path: LINKED_FEATURE, branch: "feature/billing", defaultGap: gap(3) }),
      wt({ path: "/dev/acme-platform-even", branch: "feature/even", defaultGap: gap(0) }),
      wt({
        path: "/dev/acme-platform-release",
        branch: "release/2.1",
        isMissing: true,
        defaultGap: gap(5),
      }),
    ],
    branches: [
      { name: "chore/deps", kind: "local", headShortHash: "aaa1111", defaultGap: gap(40) },
      { name: "fix/editor-scroll", kind: "local", headShortHash: "bbb2222", defaultGap: gap(0) },
      { name: "origin/experiment", kind: "remote", headShortHash: "ccc3333" },
    ],
  };
  onSwitch.mockClear();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "list_worktrees_and_branches") return Promise.resolve(context);
    if (cmd === "list_graduation_queue") return Promise.resolve({ projectKey: "p", runs });
    if (cmd === "get_upstream_sync_state")
      return Promise.resolve({ hasRemote: true, hasUpstream: true, ahead: 0, behind: 0 });
    if (cmd === "append_log_records") return Promise.resolve();
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
});

afterEach(cleanup);

function renderSelector() {
  const onOpenUpdateFromMain = vi.fn();
  const onOpenRun = vi.fn();
  render(
    <WorktreeSelector
      active={ACTIVE}
      onSwitch={onSwitch}
      onOpenUpdateFromMain={onOpenUpdateFromMain}
      onOpenRun={onOpenRun}
    />,
  );
  return { onOpenUpdateFromMain, onOpenRun };
}

const openDropdown = async () => {
  await userEvent.click(screen.getByTestId("worktree-selector"));
  await screen.findByTestId("worktree-group");
};

/** The row container of the worktree whose path is `path`. */
const worktreeRow = (path: string) =>
  within(screen.getByTestId("worktree-group")).getByTitle(path).closest(".wt-select__wt-row") as HTMLElement;

describe("the default-branch gap on selector rows (WTS)", () => {
  it("WTS-FR-TCYJ: worktree rows and local branch rows above zero show `main +N`; others show none", async () => {
    renderSelector();
    await openDropdown();
    expect(within(worktreeRow(REPO)).getByTestId("worktree-default-gap")).toHaveTextContent("main +12");
    expect(within(worktreeRow(LINKED_FEATURE)).getByTestId("worktree-default-gap")).toHaveTextContent(
      "main +3",
    );
    expect(within(worktreeRow("/dev/acme-platform-main")).queryByTestId("worktree-default-gap")).toBeNull();
    expect(within(worktreeRow("/dev/acme-platform-even")).queryByTestId("worktree-default-gap")).toBeNull();
    const branches = screen.getByTestId("branch-group");
    expect(within(branches).getByTitle("chore/deps")).toHaveTextContent("main +40");
    expect(within(branches).getByTitle("fix/editor-scroll")).not.toHaveTextContent("main +");
    expect(within(branches).getByTitle("origin/experiment")).not.toHaveTextContent("main +");
  });

  it("WTS-FR-HHRF: the button shows on worktree rows above zero that are not missing, and on no branch row", async () => {
    renderSelector();
    await openDropdown();
    expect(within(worktreeRow(REPO)).getByTestId("worktree-update-from-main")).toHaveTextContent(
      "Update from main",
    );
    expect(within(worktreeRow(LINKED_FEATURE)).getByTestId("worktree-update-from-main")).toBeInTheDocument();
    expect(within(worktreeRow("/dev/acme-platform-even")).queryByTestId("worktree-update-from-main")).toBeNull();
    expect(within(worktreeRow("/dev/acme-platform-release")).queryByTestId("worktree-update-from-main")).toBeNull();
    expect(within(screen.getByTestId("branch-group")).queryByTestId("worktree-update-from-main")).toBeNull();
  });

  it("WTS-FR-HHRF, WTS-FR-PNTV, WTS-FR-VAGT: the button opens the window for that worktree, closes the dropdown, and activates no row", async () => {
    const { onOpenUpdateFromMain } = renderSelector();
    await openDropdown();
    await userEvent.click(within(worktreeRow(LINKED_FEATURE)).getByTestId("worktree-update-from-main"));
    expect(onOpenUpdateFromMain).toHaveBeenCalledWith(LINKED_FEATURE);
    expect(onSwitch).not.toHaveBeenCalled();
    expect(screen.queryByTestId("worktree-group")).toBeNull();
  });

  it("WTS-FR-PNTV: the button follows its row in the tab order", async () => {
    renderSelector();
    await openDropdown();
    const row = worktreeRow(LINKED_FEATURE);
    const rowButton = within(row).getByRole("menuitem");
    const update = within(row).getByTestId("worktree-update-from-main");
    expect(rowButton.compareDocumentPosition(update) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(rowButton.contains(update)).toBe(false);
  });

  it("WTS-FR-PNTV: while a transfer runs, the button is not activatable", async () => {
    const { onOpenUpdateFromMain } = renderSelector();
    await openDropdown();
    await act(async () => fire("git-output-line", { operation: "push", line: "Pushing" }));
    const update = within(worktreeRow(LINKED_FEATURE)).getByTestId("worktree-update-from-main");
    await waitFor(() => expect(update).toBeDisabled());
    await userEvent.click(update);
    expect(onOpenUpdateFromMain).not.toHaveBeenCalled();
  });

  it("WTS-FR-SZBA: a row whose branch a run updates shows `Updating from main…`, which opens the run", async () => {
    runs = [
      {
        id: "run-7",
        state: "queued",
        merge: {
          pull: {
            branch: "feature/billing",
            upstream: "origin/main",
            source: "default_branch",
            worktreePath: LINKED_FEATURE,
            strategy: "merge",
          },
        },
      } as unknown as GraduationRun,
    ];
    const { onOpenRun } = renderSelector();
    await openDropdown();
    const running = await within(worktreeRow(LINKED_FEATURE)).findByTestId("worktree-update-running");
    expect(running).toHaveTextContent("Updating from main…");
    expect(within(worktreeRow(LINKED_FEATURE)).queryByTestId("worktree-update-from-main")).toBeNull();
    await userEvent.click(running);
    expect(onOpenRun).toHaveBeenCalledWith("run-7");
  });
});
