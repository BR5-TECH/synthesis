/**
 * Overlay exclusivity, the empty states, the task-row actions, the pending
 * proposal marker, and the status filter's toggle row
 * (`../../specifications/ui/DRP-tasks-panel.md`, DRP-FR-07 … DRP-FR-19).
 */
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import {
  act,
  cleanup,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

/**
 * The panel opens surfaces that subscribe to backend channels — the Information
 * modal listens for `"task statistics changed"` (DFI-FR-ZGBU) — and `listen`
 * reaches for a Tauri IPC context that does not exist under jsdom. Mocked
 * beside `invoke` for the same reason `invoke` is: a UI test must not need the
 * Tauri runtime, and an un-mocked subscription rejects on a microtask nothing
 * in the test is awaiting, which fails the run without failing an assertion.
 */
const listenMock = vi.fn(async (_name: string, _handler: unknown) => () => {});
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: unknown) => listenMock(name, handler),
}));

import {
  TASKS,
  flat,
  folderRow,
  nested,
  openTaskMenu,
  openFolderMenu,
  renderPanel,
} from "../test/tasksPanelFixtures";
import type { TaskHierarchy, TaskSummary } from "../types";
import { pickSelector, selectorValue } from "../test/selectors";
import { resetPanelReveals } from "../state/panelReveal";
import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";

/** Every `invoke` of one operation, in the order they were made. */
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  // Module-level, like the preferences cache: reveal nonces are minted from
  // one counter for the app's life, so a suite that does not reset finds its
  // first request already consumed by the previous one.
  resetPanelReveals();
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd === "list_tasks") return flat();
    if (cmd === "delete_task") return null;
    // DRS-FR-17: the real backend matches names *and* file contents. This
    // stand-in matches names alone, which is enough for every test that is not
    // about content matching; the ones that are override it.
    if (cmd === "search_tasks") {
      const text = String((args as { text: string }).text).toLowerCase();
      return TASKS.filter((d) => d.name.toLowerCase().includes(text)).map(
        (d) => ({ taskId: d.id, matchedIn: "name" }),
      );
    }
    return otherCommand(cmd);
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("Tasks panel (DRP-tasks-panel.md)", () => {
  // -------------------------------------------------------------------------
  // Overlay exclusivity (DRP-FR-16, DRP-FR-24) and the empty states (DRP-FR-06, DRP-FR-29, DRP-FR-15, SNV-FR-60, SNV-FR-61)
  // -------------------------------------------------------------------------

  it("DRP-FR-16, DRP-FR-24: at most one floating surface is open, and an inline field closes with it", async () => {
    invokeMock.mockImplementation(async (cmd) =>
      cmd === "list_tasks" ? nested() : otherCommand(cmd),
    );
    renderPanel();
    await screen.findByText("scratch");

    // A task dropdown, then its delete confirmation: the dropdown is dismissed.
    await act(async () => void openTaskMenu("scratch"));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Delete change" })).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls("delete_task")).toHaveLength(0);

    // An open inline field closes, uncommitted, when a menu opens.
    await act(async () => void openFolderMenu("UI"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename" }));
    expect(screen.getByLabelText("Folder name")).toBeInTheDocument();
    await act(async () => void openFolderMenu("backend"));
    expect(screen.queryByLabelText("Folder name")).not.toBeInTheDocument();
    expect(calls("rename_tasks_folder")).toHaveLength(0);
  });

  it("DRP-FR-16: an outside click dismisses the open menu", async () => {
    renderPanel();
    await screen.findByText("artifact-window");
    await act(async () => void openTaskMenu("artifact-window"));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await userEvent.click(document.body);
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("PVC-FR-HMJD, DRP-FR-06, DRP-FR-29, DRP-FR-15, SNV-FR-60, SNV-FR-61: a worktree holding neither task nor folder is the first-class empty state, in the words of a change", async () => {
    invokeMock.mockImplementation(async (cmd) =>
      cmd === "list_tasks" ? { folders: [], tasks: [] } : otherCommand(cmd),
    );
    const { onCreateTask } = renderPanel();
    await screen.findByText("No changes yet.");

    expect(screen.queryByLabelText("Change status")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Filter changes")).not.toBeInTheDocument();
    // One button to activate, not the same action twice.
    expect(screen.getAllByRole("button", { name: /change/i })).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "New change" }));
    expect(onCreateTask).toHaveBeenCalled();
  });

  it("DRP-FR-06, DRP-FR-29, DRP-FR-15, SNV-FR-60, SNV-FR-61: a worktree holding folders but no task is not that state", async () => {
    invokeMock.mockImplementation(async (cmd) =>
      cmd === "list_tasks"
        ? { folders: [{ path: "UI", parent: "" }], tasks: [] }
        : otherCommand(cmd),
    );
    renderPanel();
    await screen.findByRole("treeitem", { name: "Folder UI" });

    expect(screen.queryByText("No changes yet.")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Change status")).toBeInTheDocument();
  });

  it("DRP-FR-06, DRP-FR-29, DRP-FR-15, SNV-FR-60, SNV-FR-61: a filter matching nothing keeps both controls and stays in the tree's region", async () => {
    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === "list_tasks") return flat();
      if (cmd === "search_tasks") return [];
      return otherCommand(cmd);
    });
    renderPanel();
    await screen.findByText("artifact-window");

    await userEvent.type(screen.getByLabelText("Filter changes"), "nothing");
    expect(
      await screen.findByText("No change matches this filter."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Change status")).toBeInTheDocument();
    expect(screen.getByLabelText("Filter changes")).toHaveValue("nothing");
    expect(screen.queryByText("No changes yet.")).not.toBeInTheDocument();
  });

  // -------------------------------------------------------------------------
  // Task-row behaviour retained (DRP-FR-11, NAW-FR-25, DRP-FR-12, DRP-FR-18, DRP-FR-05, DRP-FR-07, NAW-FR-28)
  // -------------------------------------------------------------------------

  it("DRP-FR-11, NAW-FR-25: Escape leaves a task rename uncommitted and the stored name untouched", async () => {
    renderPanel();
    await screen.findByText("artifact-window");

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const field = screen.getByLabelText("Change name");
    await userEvent.clear(field);
    await userEvent.type(field, "renamed{Escape}");

    expect(calls("rename_task")).toHaveLength(0);
    expect(screen.queryByLabelText("Change name")).not.toBeInTheDocument();
    expect(screen.getByText("artifact-window")).toBeInTheDocument();
  });

  it("DRP-FR-11: committing a task rename renames its open tab and never moves it between folders", async () => {
    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === "list_tasks")
        return { folders: [{ path: "UI", parent: "" }], tasks: [{ ...TASKS[0], folder: "UI" }] };
      if (cmd === "rename_task") return { ...TASKS[0], name: "renamed" };
      return otherCommand(cmd);
    });
    const { onTaskRenamed } = renderPanel({ expanded: ["UI"] });
    await screen.findByText("artifact-window");

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const field = screen.getByLabelText("Change name");
    await userEvent.clear(field);
    await userEvent.type(field, "renamed{Enter}");

    await waitFor(() =>
      expect(onTaskRenamed).toHaveBeenCalledWith("d-archived", "renamed"),
    );
    // No folder operation was invoked: a rename never files a task elsewhere.
    expect(calls("move_task_to_folder")).toHaveLength(0);
  });

  it("DRP-FR-11: a second Enter while the rename is in flight invokes nothing, and the field is read-only meanwhile", async () => {
    let release: () => void = () => {};
    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === "list_tasks") return flat();
      if (cmd === "rename_task")
        return new Promise((resolve) => {
          release = () => resolve({ ...TASKS[0], name: "renamed" });
        });
      return otherCommand(cmd);
    });
    const { onTaskRenamed } = renderPanel();
    await screen.findByText("artifact-window");

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const field = screen.getByLabelText("Change name");
    await userEvent.clear(field);
    await userEvent.type(field, "renamed{Enter}");
    await waitFor(() => expect(calls("rename_task")).toHaveLength(1));
    await waitFor(() => expect(field).toHaveAttribute("readonly"));

    await userEvent.type(field, "{Enter}{Enter}");
    expect(calls("rename_task")).toHaveLength(1);
    expect(field).toHaveValue("renamed");

    await act(async () => release());
    await waitFor(() => expect(onTaskRenamed).toHaveBeenCalledTimes(1));
    expect(calls("rename_task")).toHaveLength(1);
  });

  it("DRP-FR-11: after a refused rename the field is editable again and a new Enter commits", async () => {
    let refuse = true;
    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === "list_tasks") return flat();
      if (cmd === "rename_task") {
        if (refuse) throw new Error("already exists in this task: notes.md");
        return { ...TASKS[0], name: "notes-2" };
      }
      return otherCommand(cmd);
    });
    const { onTaskRenamed } = renderPanel();
    await screen.findByText("artifact-window");

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const field = screen.getByLabelText("Change name");
    await userEvent.clear(field);
    await userEvent.type(field, "notes{Enter}");
    await screen.findByRole("alert");
    expect(field).not.toHaveAttribute("readonly");

    refuse = false;
    await userEvent.type(field, "-2{Enter}");
    await waitFor(() => expect(onTaskRenamed).toHaveBeenCalledTimes(1));
    expect(calls("rename_task")).toHaveLength(2);
  });

  it("DRP-FR-11, NAW-FR-25: a name the binding cannot honour is refused against the field", async () => {
    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === "list_tasks") return flat();
      if (cmd === "rename_task")
        throw new Error("already exists in this change: notes.md");
      return otherCommand(cmd);
    });
    renderPanel();
    await screen.findByText("artifact-window");

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
    const field = screen.getByLabelText("Change name");
    await userEvent.clear(field);
    await userEvent.type(field, "notes{Enter}");

    // A sentence, not the backend's text.
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The change already holds a file with that name.",
    );
    expect(screen.getByLabelText("Change name")).toHaveValue("notes");
  });

  it("DRP-FR-12: Delete confirms first, then removes the task and its tab", async () => {
    const { onTaskDeleted } = renderPanel();
    await screen.findByText("artifact-window");

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
    expect(calls("delete_task")).toHaveLength(0);

    await userEvent.click(
      within(screen.getByRole("dialog", { name: "Delete change" })).getByRole(
        "button",
        { name: "Delete" },
      ),
    );
    await waitFor(() => expect(onTaskDeleted).toHaveBeenCalledWith("d-archived"));
  });

  it("DRP-FR-18, DRP-FR-05, DRP-FR-07: Archive moves the status with no confirmation and leaves the folder alone", async () => {
    let listed: TaskHierarchy = {
      folders: [{ path: "UI", parent: "" }],
      tasks: [{ ...TASKS[1], folder: "UI" }],
    };
    invokeMock.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "list_tasks") return listed;
      if (cmd === "set_task_status") {
        const { id, status } = args as { id: string; status: string };
        listed = {
          ...listed,
          tasks: listed.tasks.map((d) =>
            d.id === id ? { ...d, status: status as TaskSummary["status"] } : d,
          ),
        };
        return { ...listed.tasks.find((d) => d.id === id) };
      }
      return otherCommand(cmd);
    });
    const { onTaskChanged, onTaskDeleted } = renderPanel({
      filter: "active",
      expanded: ["UI"],
    });
    await screen.findByText("editor-tweaks");

    await act(async () => void openTaskMenu("editor-tweaks"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Archive" }));

    await waitFor(() =>
      expect(screen.queryByText("editor-tweaks")).not.toBeInTheDocument(),
    );
    expect(calls("set_task_status")[0][1]).toEqual({
      id: "d-active",
      status: "archived",
    });
    // Nothing was confirmed, nothing was deleted, nothing was moved.
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls("delete_task")).toHaveLength(0);
    expect(calls("move_task_to_folder")).toHaveLength(0);
    expect(onTaskDeleted).not.toHaveBeenCalled();
    expect(onTaskChanged).toHaveBeenCalled();
    // DRP-FR-18: the folder it was filed in remains.
    expect(folderRow("UI")).toBeInTheDocument();
  });

  it("DRP-FR-18, NAW-FR-28: an archived task sits in the folder it was filed in and Restore returns it there", async () => {
    let listed: TaskHierarchy = {
      folders: [{ path: "UI", parent: "" }],
      tasks: [{ ...TASKS[0], folder: "UI" }],
    };
    invokeMock.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "list_tasks") return listed;
      if (cmd === "set_task_status") {
        const { id, status } = args as { id: string; status: string };
        listed = {
          ...listed,
          tasks: listed.tasks.map((d) =>
            d.id === id ? { ...d, status: status as TaskSummary["status"] } : d,
          ),
        };
        return { ...listed.tasks.find((d) => d.id === id) };
      }
      return otherCommand(cmd);
    });
    renderPanel({ filter: "archived", expanded: ["UI"] });
    await screen.findByText("artifact-window");
    // Carrying its timestamp like any other row.
    expect(document.querySelector(".task-row__meta")).not.toBeNull();

    await act(async () => void openTaskMenu("artifact-window"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Restore" }));

    await waitFor(() =>
      expect(calls("set_task_status")[0][1]).toEqual({
        id: "d-archived",
        status: "active",
      }),
    );
  });
});

describe("a proposed change (DRP-FR-19)", () => {
  it("marks a row whose task carries an undecided proposal", async () => {
    invokeMock.mockImplementation(async (cmd) =>
      cmd === "list_tasks"
        ? flat([{ ...TASKS[1], hasPendingProposal: true }])
        : otherCommand(cmd),
    );
    renderPanel();
    await screen.findByText("editor-tweaks");

    expect(screen.getByTestId("task-row-proposal")).toBeInTheDocument();
    // The panel offers no accept or decline control anywhere.
    expect(
      screen.queryByRole("button", { name: /accept|decline/i }),
    ).not.toBeInTheDocument();
  });

  it("carries no marker for a task with nothing pending", async () => {
    renderPanel();
    await screen.findByText("editor-tweaks");
    expect(screen.queryByTestId("task-row-proposal")).not.toBeInTheDocument();
  });
});

// ---------------------------------------------------------------------------
// DRP-FR-07 / SNV-FR-62 / SNV-FR-58: the status filter is the shared toggle
// row, and it sits beneath the text filter.
//
// Every scenario above injects a position through the harness, which exercises
// the tree but never the control — the wiring from the row's activation back to
// `panel.setFilter` is what these two cover.
// ---------------------------------------------------------------------------

describe("the status filter's toggle row (DRP-FR-07)", () => {
  it("narrows the tree when a position is activated, not only when one is injected", async () => {
    invokeMock.mockImplementation(async (cmd) =>
      cmd === "list_tasks" ? flat() : otherCommand(cmd),
    );
    renderPanel({ filter: "active" });
    await screen.findByText("editor-tweaks");

    // The default position: the archived task is one position away, not gone.
    expect(selectorValue("Change status")).toBe("active");
    expect(screen.queryByText("artifact-window")).not.toBeInTheDocument();

    await pickSelector("Change status", "archived");
    expect(selectorValue("Change status")).toBe("archived");
    expect(await screen.findByText("artifact-window")).toBeInTheDocument();
    expect(screen.queryByText("editor-tweaks")).not.toBeInTheDocument();

    await pickSelector("Change status", "all");
    expect(await screen.findByText("artifact-window")).toBeInTheDocument();
    expect(screen.getByText("editor-tweaks")).toBeInTheDocument();
  });

  it("sits beneath the text filter, both above the tree (SNV-FR-58)", async () => {
    invokeMock.mockImplementation(async (cmd) =>
      cmd === "list_tasks" ? flat() : otherCommand(cmd),
    );
    renderPanel({ filter: "all" });
    await screen.findByText("editor-tweaks");

    const controls = document.querySelector(".panel-controls")!;
    const text = screen.getByLabelText("Filter changes");
    const status = screen.getByRole("radiogroup", { name: "Change status" });
    const body = document.querySelector(".vpanel__body")!;

    expect(controls).toContainElement(text);
    expect(controls).toContainElement(status);
    expect(
      text.compareDocumentPosition(status) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      controls.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  it("DRP-FR-18: the archive entry on a legacy published task archives it", async () => {
    const rows: TaskSummary[] = [
      { id: "d-pub", name: "relay-endpoint", status: "published", folder: "", updatedAt: "2026-07-31T07:30:00Z" },
    ];
    invokeMock.mockImplementation(async (cmd: string) =>
      cmd === "list_tasks" ? { folders: [], tasks: rows } : otherCommand(cmd),
    );
    renderPanel({ filter: "all" });
    await screen.findByText("relay-endpoint");

    openTaskMenu("relay-endpoint");
    // It reads Archive rather than Restore: a legacy published task is not retired.
    const menu = await screen.findByRole("menu");
    const entry = within(menu).getByRole("menuitem", { name: "Archive" });
    await userEvent.click(entry);
    await waitFor(() => expect(calls("set_task_status")).toHaveLength(1));
    expect(calls("set_task_status")[0][1]).toEqual({
      id: "d-pub",
      status: "archived",
    });
  });

  it("DRP-FR-35: a legacy published row is not locked — every entry is enabled and it drags", async () => {
    const rows: TaskSummary[] = [
      { id: "d-pub", name: "relay-endpoint", status: "published", folder: "", updatedAt: "2026-07-31T07:30:00Z" },
    ];
    invokeMock.mockImplementation(async (cmd: string) =>
      cmd === "list_tasks" ? { folders: [], tasks: rows } : otherCommand(cmd),
    );
    renderPanel({ filter: "all" });
    await screen.findByText("relay-endpoint");

    openTaskMenu("relay-endpoint");
    const menu = await screen.findByRole("menu");
    // Publication is a fact about where the prompt was sent rather than a hold
    // on the task, so nothing here is disabled the way a graduated row's is.
    for (const name of ["Open", "Rename…", "Move to Folder…", "Archive", "Delete"]) {
      expect(within(menu).getByRole("menuitem", { name }), name).toBeEnabled();
    }
    // And the panel offers no publication action of its own.
    expect(within(menu).queryByRole("menuitem", { name: /Publish/ })).toBeNull();
    await userEvent.keyboard("{Escape}");

    const row = screen.getByText("relay-endpoint").closest(".task-row");
    expect(row).toHaveAttribute("draggable", "true");
  });
});
