/**
 * The publication marker of a Tasks panel row, and the statuses each filter
 * position admits now that publication changes no status
 * (`DRP-tasks-panel.md` DRP-FR-07, DRP-FR-08, DRP-FR-TQUB, DRP-FR-MZEA).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

import { taskRow, flat, renderPanel } from "../test/tasksPanelFixtures";
import { resetPanelReveals } from "../state/panelReveal";
import { pickSelector, selectorValue, selectorValues } from "../test/selectors";
import { blocksFor, decl, sheet } from "../test/cssRules";
import type { TaskListPublication, TaskStatus, TaskSummary } from "../types";

/** Four hours and one minute ago, so the relative text is `4h ago`. */
const FOUR_HOURS_AGO = () => new Date(Date.now() - (4 * 60 + 1) * 60_000).toISOString();

const publication = (issueNumber: number): TaskListPublication => ({
  repositoryHost: "github.com",
  repositoryOwner: "acme",
  repositoryName: "platform",
  issueNumber,
  issueUrl: `https://github.com/acme/platform/issues/${issueNumber}`,
  publishedAt: FOUR_HOURS_AGO(),
});

const row = (
  id: string,
  status: TaskStatus,
  over: Partial<TaskSummary> = {},
): TaskSummary => ({
  id,
  name: `${status}-task`,
  status,
  folder: "",
  updatedAt: "2026-07-31T08:00:00Z",
  ...over,
});

let tasks: TaskSummary[];
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  resetPanelReveals();
  tasks = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "list_tasks") return flat(tasks);
    if (cmd === "open_publication_issue" || cmd === "append_log_records") return undefined;
    if (cmd === "search_tasks") return [];
    throw new Error(`unexpected command: ${cmd}`);
  });
});
afterEach(cleanup);

describe("Publication marker (DRP-FR-TQUB, DRP-FR-MZEA)", () => {
  it("DRP-FR-TQUB, DRP-FR-08: a row with a publication record shows the marker on every status", async () => {
    tasks = [
      row("d-active", "active", { publication: publication(1) }),
      row("d-archived", "archived", { publication: publication(2) }),
      row("d-graduated", "graduated", { publication: publication(3) }),
      row("d-published", "published", { publication: publication(4) }),
      row("d-plain", "active", { name: "plain-task" }),
    ];
    renderPanel({ filter: "all" });
    await waitFor(() => taskRow("active-task"));

    for (const name of ["active-task", "archived-task", "graduated-task", "published-task"]) {
      const marker = within(taskRow(name)).getByTestId("task-publication-marker");
      expect(marker, name).toHaveTextContent("Published");
      expect(marker, name).toHaveClass("tasks-tree__badge");
      expect(marker, name).toHaveAttribute("title", "Published · 4h ago");
      expect(marker, name).toHaveAccessibleName("Published · 4h ago");
    }
    // A legacy published row with a record shows one label: the marker.
    expect(within(taskRow("published-task")).queryByTestId("task-published-marker")).toBeNull();
    expect(within(taskRow("published-task")).getAllByText("Published")).toHaveLength(1);
    // A row with no record shows no marker.
    expect(within(taskRow("plain-task")).queryByTestId("task-publication-marker")).toBeNull();
  });

  it("DRP-FR-TQUB: a legacy published row with no record keeps its label and shows no marker", async () => {
    tasks = [row("d-published", "published")];
    renderPanel({ filter: "all" });
    const published = await waitFor(() => taskRow("published-task"));
    expect(within(published).getByTestId("task-published-marker")).toHaveTextContent("Published");
    expect(within(published).queryByTestId("task-publication-marker")).toBeNull();
  });

  it("DRP-FR-MZEA: activating the marker opens the newest record's issue and not the task", async () => {
    tasks = [row("d-active", "active", { publication: publication(7) })];
    const { onOpenTask } = renderPanel({ filter: "all" });
    await waitFor(() => taskRow("active-task"));

    await userEvent.click(screen.getByTestId("task-publication-marker"));
    await waitFor(() => expect(calls("open_publication_issue")).toHaveLength(1));
    expect(calls("open_publication_issue")[0][1]).toEqual({
      taskId: "d-active",
      url: "https://github.com/acme/platform/issues/7",
    });
    expect(onOpenTask).not.toHaveBeenCalled();

    // The keyboard reaches the same route, and Enter on the marker does not
    // open the task either.
    screen.getByTestId("task-publication-marker").focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(calls("open_publication_issue")).toHaveLength(2));
    expect(onOpenTask).not.toHaveBeenCalled();

    // Space on the marker does the same.
    screen.getByTestId("task-publication-marker").focus();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(calls("open_publication_issue")).toHaveLength(3));
    expect(onOpenTask).not.toHaveBeenCalled();
  });

  it("DRP-FR-TQUB: the marker is a badge and shows the accent colour on hover and focus", () => {
    const css = sheet("components/the-tasks-tree.css");
    // The badge look comes from `.tasks-tree__badge` alone.
    const own = blocksFor(css, ".tasks-tree__publication");
    expect(own, "no rule for .tasks-tree__publication").toHaveLength(1);
    for (const prop of ["border", "padding", "font-size", "color"]) {
      expect(decl(own[0], prop), prop).toBeNull();
    }
    for (const state of [":hover", ":focus-visible"]) {
      const blocks = blocksFor(css, `.tasks-tree__publication${state}`);
      expect(blocks.map((b) => decl(b, "color")), state).toContain("var(--accent)");
      expect(blocks.map((b) => decl(b, "border-color")), state).toContain("var(--accent)");
    }
    // One focus ring, the one the rows of the tree use.
    const focus = blocksFor(css, ".tasks-tree__publication:focus-visible");
    expect(focus.map((b) => decl(b, "outline"))).toContain("1px solid var(--accent)");
  });

  it("DRP-FR-MZEA: a refused open is reported on the row", async () => {
    tasks = [row("d-active", "active", { publication: publication(7) })];
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_tasks") return flat(tasks);
      if (cmd === "append_log_records") return undefined;
      if (cmd === "open_publication_issue") throw new Error("task_not_found: gone");
      throw new Error(`unexpected command: ${cmd}`);
    });
    renderPanel({ filter: "all" });
    await waitFor(() => taskRow("active-task"));
    await userEvent.click(screen.getByTestId("task-publication-marker"));
    expect(await within(taskRow("active-task")).findByRole("alert")).toBeInTheDocument();
  });

  it("DRP-FR-MZEA: the marker leaves the second line as it was", async () => {
    tasks = [row("d-active", "active", { publication: publication(7) })];
    renderPanel({ filter: "all" });
    const active = await waitFor(() => taskRow("active-task"));
    const meta = active.querySelector(".task-row__meta");
    expect(meta).not.toBeNull();
    // The timestamp of the task's last activity, and no publication text.
    expect(within(meta as HTMLElement).getByTitle("2026-07-31T08:00:00Z")).toBeInTheDocument();
    expect(meta).not.toHaveTextContent(/Published/);
  });
});

describe("Filter positions with a legacy published task (DRP-FR-07, DRP-FR-08)", () => {
  const mixed = () => [
    row("d-grad", "graduated", { publication: publication(1) }),
    row("d-pub", "published"),
    row("d-active", "active", { publication: publication(2) }),
    row("d-arch", "archived"),
  ];

  it("DRP-FR-07: the graduated position admits graduated tasks alone", async () => {
    tasks = mixed();
    renderPanel({ filter: "graduated" });
    await waitFor(() => taskRow("graduated-task"));
    expect(screen.queryByText("published-task")).toBeNull();
    // A publication record does not admit a task to the graduated position.
    expect(screen.queryByText("active-task")).toBeNull();
    expect(screen.queryByText("archived-task")).toBeNull();
  });

  it("DRP-FR-07, DRP-FR-08: the active position admits a legacy published task, which keeps its label", async () => {
    tasks = mixed();
    renderPanel({ filter: "active" });
    await waitFor(() => taskRow("active-task"));
    const published = taskRow("published-task");
    expect(within(published).getByTestId("task-published-marker")).toHaveTextContent("Published");
    expect(screen.queryByText("graduated-task")).toBeNull();
    expect(screen.queryByText("archived-task")).toBeNull();
  });

  it("DRP-FR-08, DRP-FR-TQUB: in the active position a legacy published row with a record shows one label", async () => {
    tasks = [row("d-pub", "published", { publication: publication(3) })];
    renderPanel({ filter: "active" });
    const published = await waitFor(() => taskRow("published-task"));
    expect(within(published).getByTestId("task-publication-marker")).toHaveTextContent("Published");
    expect(within(published).queryByTestId("task-published-marker")).toBeNull();
    expect(within(published).getAllByText("Published")).toHaveLength(1);
  });

  it("DRP-FR-08: the graduated position keeps the Graduated label", async () => {
    tasks = mixed();
    renderPanel({ filter: "graduated" });
    const graduated = await waitFor(() => taskRow("graduated-task"));
    expect(within(graduated).getByTestId("task-graduated-marker")).toHaveTextContent("Implemented");
  });

  it("DRP-FR-34: a reveal of a legacy published task keeps the active position", async () => {
    tasks = mixed();
    const { revealTask } = renderPanel({ filter: "active" });
    await waitFor(() => taskRow("published-task"));

    act(() => revealTask("d-pub"));
    await waitFor(() =>
      expect(taskRow("published-task")).toHaveAttribute("aria-selected", "true"),
    );
    // The active position already admits the row, so nothing is relaxed.
    expect(selectorValue("Change status")).toBe("active");
  });

  it("DRP-FR-07: the all-tasks position admits every status", async () => {
    tasks = mixed();
    renderPanel({ filter: "all" });
    await waitFor(() => taskRow("graduated-task"));
    for (const name of ["published-task", "active-task", "archived-task"]) {
      expect(taskRow(name)).toBeInTheDocument();
    }
  });
});

describe("The published position (DRP-FR-07, DRP-FR-GBVS)", () => {
  const mixed = () => [
    row("d-active", "active", { publication: publication(1) }),
    row("d-arch", "archived", { publication: publication(2) }),
    row("d-grad", "graduated", { publication: publication(3) }),
    row("d-pub", "published", { publication: publication(4) }),
    row("d-legacy", "published", { name: "legacy-task" }),
    row("d-plain", "active", { name: "plain-task" }),
    row("d-shadow", "github_shadow", { name: "shadow-task", publication: publication(5) }),
  ];

  it("DRP-FR-GBVS: admits every task with a publication record, on any status, and no other", async () => {
    tasks = mixed();
    renderPanel({ filter: "published" });
    await waitFor(() => taskRow("active-task"));
    for (const name of [
      "active-task",
      "archived-task",
      "graduated-task",
      "published-task",
      "shadow-task",
    ]) {
      expect(taskRow(name), name).toBeInTheDocument();
    }
    // The legacy `published` status alone does not admit a task.
    expect(screen.queryByText("legacy-task")).toBeNull();
    expect(screen.queryByText("plain-task")).toBeNull();
  });

  it("DRP-FR-07, DRP-FR-GBVS: activating the fifth button narrows the tree to published tasks", async () => {
    tasks = mixed();
    renderPanel({ filter: "active" });
    await waitFor(() => taskRow("plain-task"));
    expect(screen.queryByText("archived-task")).toBeNull();

    await pickSelector("Change status", "published");
    expect(selectorValue("Change status")).toBe("published");
    await waitFor(() => expect(screen.queryByText("plain-task")).toBeNull());
    expect(taskRow("archived-task")).toBeInTheDocument();
    expect(taskRow("graduated-task")).toBeInTheDocument();
  });

  it("DRP-FR-GBVS, DRP-FR-08: rows state their own stored status as in all tasks", async () => {
    tasks = mixed();
    renderPanel({ filter: "published" });
    await waitFor(() => taskRow("archived-task"));
    expect(within(taskRow("archived-task")).getByTestId("task-archived-marker")).toBeInTheDocument();
    expect(within(taskRow("graduated-task")).getByTestId("task-graduated-marker")).toHaveTextContent(
      "Implemented",
    );
    // A legacy published row with a record shows one label: the marker.
    expect(within(taskRow("published-task")).getAllByText("Published")).toHaveLength(1);
    expect(within(taskRow("active-task")).getByTestId("task-publication-marker")).toBeInTheDocument();
  });

  it("DRP-FR-GBVS, DRP-FR-13: the text filter narrows the published position", async () => {
    tasks = mixed();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_tasks") return flat(tasks);
      if (cmd === "append_log_records") return undefined;
      if (cmd === "search_tasks")
        return [
          { taskId: "d-arch", matchedIn: "name" },
          { taskId: "d-plain", matchedIn: "name" },
        ];
      throw new Error(`unexpected command: ${cmd}`);
    });
    renderPanel({ filter: "published", text: "draft" });
    await waitFor(() => taskRow("archived-task"));
    await waitFor(() => expect(screen.queryByText("active-task")).toBeNull());
    // The search result has landed: the task both filters admit stays.
    expect(taskRow("archived-task")).toBeInTheDocument();
    // The text admits it, the position does not: both must admit a task.
    expect(screen.queryByText("plain-task")).toBeNull();
  });

  it("DRP-FR-GBVS, DRP-FR-29: a folder with no published task still renders", async () => {
    tasks = [row("d-plain", "active", { name: "plain-task", folder: "UI" })];
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_tasks") return { folders: [{ path: "UI", parent: "" }], tasks };
      if (cmd === "append_log_records") return undefined;
      throw new Error(`unexpected command: ${cmd}`);
    });
    renderPanel({ filter: "published", expanded: ["UI"] });
    expect(await screen.findByText("UI")).toBeInTheDocument();
    expect(screen.queryByText("plain-task")).toBeNull();
  });

  it("DRP-FR-34, DRP-FR-GBVS: a reveal of a published task keeps the published position", async () => {
    tasks = mixed();
    const { revealTask } = renderPanel({ filter: "published" });
    await waitFor(() => taskRow("archived-task"));

    act(() => revealTask("d-arch"));
    await waitFor(() => expect(taskRow("archived-task")).toHaveAttribute("aria-selected", "true"));
    expect(selectorValue("Change status")).toBe("published");
  });

  it("DRP-FR-34: a reveal of an unpublished task relaxes the published position to all tasks", async () => {
    tasks = mixed();
    const { revealTask } = renderPanel({ filter: "published" });
    await waitFor(() => taskRow("active-task"));

    act(() => revealTask("d-plain"));
    await waitFor(() => expect(taskRow("plain-task")).toHaveAttribute("aria-selected", "true"));
    expect(selectorValue("Change status")).toBe("all");
  });
});

// SNV-FR-63 with five positions: jsdom lays nothing out, so the widths are
// stubbed as `Library.lens.test.tsx` stubs them.
describe("The five-button status row at a narrow width (SNV-FR-63, DRP-FR-07)", () => {
  const BUTTON_W = 40;
  const originalOffsetWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "offsetWidth");
  const originalClientWidth = Object.getOwnPropertyDescriptor(Element.prototype, "clientWidth");
  let rowWidth = 1000;
  let observers: (() => void)[] = [];

  beforeEach(() => {
    rowWidth = 1000;
    observers = [];
    Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
      configurable: true,
      get(this: HTMLElement) {
        return this.dataset.value ? BUTTON_W : 0;
      },
    });
    Object.defineProperty(Element.prototype, "clientWidth", {
      configurable: true,
      get(this: Element) {
        return this.classList.contains("selector-row") ? rowWidth : 0;
      },
    });
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(cb: () => void) {
          observers.push(cb);
        }
        observe() {}
        disconnect() {}
      },
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    if (originalOffsetWidth)
      Object.defineProperty(HTMLElement.prototype, "offsetWidth", originalOffsetWidth);
    if (originalClientWidth)
      Object.defineProperty(Element.prototype, "clientWidth", originalClientWidth);
  });

  const resizeTo = async (width: number) => {
    await act(async () => {
      rowWidth = width;
      observers.forEach((cb) => cb());
    });
  };

  it("SNV-FR-63, DRP-FR-07: keeps Active, Published, and the active position at every width", async () => {
    tasks = [row("d-active", "active")];
    renderPanel({ filter: "graduated" });
    await waitFor(() => expect(selectorValues("Change status")).toHaveLength(5));

    await resizeTo(2 * BUTTON_W + 4);
    expect(selectorValues("Change status")).toEqual(["active", "graduated", "published"]);
    expect(selectorValue("Change status")).toBe("graduated");

    await resizeTo(1000);
    expect(selectorValues("Change status")).toEqual([
      "active",
      "archived",
      "graduated",
      "all",
      "published",
    ]);
  });
});
