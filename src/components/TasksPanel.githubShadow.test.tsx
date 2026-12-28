/**
 * GitHub-shadow rows of the Tasks panel (`DRP-tasks-panel.md` DRP-FR-ZRJJ,
 * DRP-FR-YVXS, DRP-FR-NPZO, DRP-FR-YYZU, DRP-FR-10).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

import { taskRow, flat, openTaskMenu, renderPanel } from "../test/tasksPanelFixtures";
import { resetPanelReveals } from "../state/panelReveal";
import type { TaskSummary, GithubIssueLink } from "../types";

const ISSUE: GithubIssueLink = {
  repositoryOwner: "acme",
  repositoryName: "platform",
  issueNumber: 9,
  issueUrl: "https://github.com/acme/platform/issues/9",
  projectNodeId: "P1",
  claimState: "claimed",
};

const shadow = (over: Partial<TaskSummary> = {}): TaskSummary => ({
  id: "gh-1",
  name: "cache-invalidation",
  status: "github_shadow",
  folder: "",
  updatedAt: "2026-09-30T10:00:00Z",
  githubIssue: ISSUE,
  ...over,
});
const plain: TaskSummary = {
  id: "d-plain",
  name: "plain-task",
  status: "active",
  folder: "",
  updatedAt: "2026-09-29T10:00:00Z",
};

let tasks: TaskSummary[];
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  resetPanelReveals();
  tasks = [shadow(), plain];
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) =>
    cmd === "list_tasks" ? flat(tasks) : undefined,
  );
});
afterEach(cleanup);

const menuItems = () =>
  within(screen.getByRole("menu"))
    .getAllByRole("menuitem")
    .map((m) => m.textContent);

describe("GitHub-shadow rows", () => {
  it("DRP-FR-ZRJJ: a shadow row carries a GitHub marker naming repository and issue, and reads GitHub issue", async () => {
    renderPanel();
    const row = await waitFor(() => taskRow("cache-invalidation"));
    expect(within(row).getByTestId("task-github-marker")).toHaveTextContent(
      "acme/platform#9",
    );
    expect(within(row).getByTestId("task-github-task-marker")).toHaveTextContent(
      "GitHub issue",
    );
    expect(within(taskRow("plain-task")).queryByTestId("task-github-marker")).toBeNull();
  });

  it("DRP-FR-ZRJJ: a shadow row that reports graduated reads Graduated", async () => {
    tasks = [shadow({ status: "graduated" })];
    renderPanel();
    const row = await waitFor(() => taskRow("cache-invalidation"));
    expect(within(row).getByTestId("task-graduated-marker")).toHaveTextContent("Implemented");
    expect(within(row).queryByTestId("task-github-task-marker")).toBeNull();
    expect(within(row).getByTestId("task-github-marker")).toBeInTheDocument();
  });

  it("DRP-FR-YVXS: the active position admits github_shadow; graduated admits a graduated shadow", async () => {
    tasks = [shadow(), shadow({ id: "gh-2", name: "done-task", status: "graduated" }), plain];
    renderPanel({ filter: "active" });
    await waitFor(() => taskRow("cache-invalidation"));
    expect(taskRow("plain-task")).toBeInTheDocument();
    expect(screen.queryByRole("treeitem", { name: /^Change done-task/ })).toBeNull();
    cleanup();

    renderPanel({ filter: "graduated" });
    await waitFor(() => taskRow("done-task"));
    expect(screen.queryByRole("treeitem", { name: /^Change cache-invalidation/ })).toBeNull();
  });

  it("DRP-FR-NPZO / DRP-FR-10: the menu offers Open, Information, Graduate…, Open issue on GitHub, and disables the rest with the reason", async () => {
    renderPanel();
    await waitFor(() => taskRow("cache-invalidation"));
    await act(async () => void openTaskMenu("cache-invalidation"));
    expect(menuItems()).toEqual([
      "Open",
      "Information",
      "Implement…",
      "Open issue on GitHub",
      "Rename…",
      "Move to Folder…",
      "Plan this with @planner",
      "Archive",
      "Delete",
    ]);
    for (const name of ["Rename…", "Move to Folder…", "Archive", "Delete"]) {
      const item = screen.getByRole("menuitem", { name });
      expect(item).toHaveAttribute("aria-disabled", "true");
      expect(item).toHaveAttribute("title", expect.stringMatching(/mirrors a GitHub issue/));
    }
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(screen.queryByRole("dialog", { name: "Delete change" })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Implement…" })).not.toHaveAttribute(
      "aria-disabled",
    );
  });

  it("DRP-FR-NPZO: a shadow row cannot be dragged", async () => {
    renderPanel();
    const row = await waitFor(() => taskRow("cache-invalidation"));
    expect(row).toHaveAttribute("draggable", "false");
    expect(taskRow("plain-task")).toHaveAttribute("draggable", "true");
    fireEvent.dragStart(row);
    expect(row.className).not.toContain("dragging");
  });

  it("DRP-FR-YYZU: Graduate… opens the start dialog for that task and invokes nothing itself", async () => {
    const { onGraduateTask } = renderPanel();
    await waitFor(() => taskRow("cache-invalidation"));
    await act(async () => void openTaskMenu("cache-invalidation"));
    const before = invokeMock.mock.calls.length;
    await userEvent.click(screen.getByRole("menuitem", { name: "Implement…" }));
    expect(onGraduateTask).toHaveBeenCalledWith("gh-1", "cache-invalidation");
    expect(invokeMock.mock.calls.slice(before).map((c) => c[0])).not.toContain(
      "start_graduation",
    );
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("DRP-FR-YYZU: Graduate… is disabled while a run holds the task or once it is graduated", async () => {
    tasks = [
      shadow({
        graduation: {
          runId: "r1",
          state: "working",
          locked: true,
          graduated: false,
        },
      }),
      shadow({ id: "gh-2", name: "done-task", status: "graduated" }),
    ];
    const { onGraduateTask } = renderPanel();
    await waitFor(() => taskRow("cache-invalidation"));
    await act(async () => void openTaskMenu("cache-invalidation"));
    const held = screen.getByRole("menuitem", { name: "Implement…" });
    expect(held).toHaveAttribute("aria-disabled", "true");
    expect(held).toHaveAttribute("title", "An implementation run already holds this change");
    await userEvent.click(held);
    expect(onGraduateTask).not.toHaveBeenCalled();

    await act(async () => void openTaskMenu("done-task"));
    expect(screen.getByRole("menuitem", { name: "Implement…" })).toHaveAttribute(
      "title",
      "This change has already been implemented",
    );
  });

  it("DRP-FR-YYZU: Open issue on GitHub invokes open publication issue with the task's issue URL", async () => {
    renderPanel();
    await waitFor(() => taskRow("cache-invalidation"));
    await act(async () => void openTaskMenu("cache-invalidation"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Open issue on GitHub" }));
    await waitFor(() => expect(calls("open_publication_issue")).toHaveLength(1));
    expect(calls("open_publication_issue")[0][1]).toEqual({
      taskId: "gh-1",
      url: ISSUE.issueUrl,
    });
  });
});
