import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { listen } from "@tauri-apps/api/event";

import App from "./App";
import { openSurfaceDocument, resetSurfaceDocumentForTest } from "./state/surfaceDocument";
import { emptyConversation } from "./test/emptyConversation";
import { treeCommand } from "./test/treeCommands";
import type { TreeNode } from "./types";
import { resetAppPreferencesCache } from "./state/appPreferences";
import { resetLayoutPreferencesCache } from "./state/layoutPreferences";
import { letWriteLand } from "./test/autosave";
import { cancelAllScheduledWrites } from "./state/writeSchedule";

const listenMock = vi.mocked(listen);

// App-level wiring for the native File menu (SNV-FR-23..26). The menu is built
// in the Rust shell; each activation reaches the frontend as a Tauri event
// (`menu:new-folder` / `menu:new-artifact` / `menu:close-project`). These tests
// capture those listeners and fire them to assert the UI hand-off:
//   - NFI-FR-06, NFW-FR-06, NTA-FR-07, SNV-FR-24: New Folder / New Artifact each open the modal that owns their
//     creation experience (NFW-new-folder.md / NAW-new-artifact.md).
//   - PST-FR-14, ASC-FR-14, SNV-FR-25: Close Project returns to the Project picker (OVW-FR-02).
// SNV-FR-23, SWN-FR-14 (the menu renders with its four items in order) and SNV-FR-26 (Exit
// quits via the native role) are native-menu behaviors covered in the Rust
// suite / verified manually.

const invokeMock = vi.fn();
const isFullscreenMock = vi.fn(async () => false);
const setFullscreenMock = vi.fn(async (_v: boolean) => {});
type BusHandler = (event: { payload: unknown }) => void;

// Every registered handler, per event name. An array rather than a single
// handler because `listen` really does support more than one subscriber on a
// channel, and more than one part of the shell uses that: the artifact edit
// store and the Flow store both watch `"artifact changed externally"` and answer
// it differently (EXC-FR-VNLZ / FLO-FR-31). A last-one-wins mock would silently
// disconnect whichever registered first.
let busHandlers: Record<string, BusHandler[]> = {};
// The view the tests read: one callable per event that fans out to every
// handler registered for it, and no key at all once the last one detaches.
let listeners: Record<string, BusHandler> = {};

function refreshListeners() {
  listeners = {};
  for (const [event, handlers] of Object.entries(busHandlers)) {
    if (handlers.length === 0) continue;
    listeners[event] = (e) => {
      for (const h of [...handlers]) h(e);
    };
  }
}

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, cb: BusHandler) => {
    (busHandlers[event] ??= []).push(cb);
    refreshListeners();
    return () => {
      busHandlers[event] = (busHandlers[event] ?? []).filter((h) => h !== cb);
      refreshListeners();
    };
  }),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
vi.mock("@tauri-apps/api/window", () => {
  class LogicalSize {
    constructor(
      public width: number,
      public height: number,
    ) {}
  }
  // Captured `onResized` handler so a re-show after leaving full-screen settles
  // (the picker awaits the post-exit resize before sizing/centering).
  let resizeHandler: (() => void) | null = null;
  const win = {
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
    maximize: async () => {},
    isFullscreen: async () => isFullscreenMock(),
    setFullscreen: async (v: boolean) => {
      await setFullscreenMock(v);
      if (v === false && resizeHandler) resizeHandler();
    },
    outerSize: async () => ({ width: 1440, height: 900 }),
    onResized: async (cb: () => void) => {
      resizeHandler = cb;
      return () => {
        resizeHandler = null;
      };
    },
    scaleFactor: async () => 1,
  };
  return {
    LogicalSize,
    getCurrentWindow: () => win,
    availableMonitors: async () => [
      {
        name: "primary",
        size: { width: 2560, height: 1440 },
        position: { x: 0, y: 0 },
        workArea: { position: { x: 0, y: 0 }, size: { width: 2560, height: 1400 } },
        scaleFactor: 1,
      },
    ],
  };
});

/** The project tree every tree read is answered from (`test/treeCommands.ts`). */
const TREE: TreeNode = {
  id: "",
  name: "acme",
  path: "",
  nodeKind: "folder",
  children: [
    {
      id: "a.md",
      name: "a.md",
      path: "a.md",
      nodeKind: "file",
      artifactType: "spec",
    },
    {
      id: "b.md",
      name: "b.md",
      path: "b.md",
      nodeKind: "file",
      artifactType: "spec",
    },
  ],
};

function defaultInvoke(cmd: string, args?: Record<string, unknown>) {
  const read = treeCommand(cmd, args, TREE);
  if (read) return read;
  switch (cmd) {
    case "list_recent_projects":
      return [
        { name: "acme", path: "~/dev/acme", lastOpenedAt: "2026-05-15T10:00:00Z" },
      ];
    case "open_project_at_path":
    case "resolve_project_at_path":
      return { name: "acme", path: "~/dev/acme" };
    case "load_layout_preferences":
      return null;
    case "load_app_preferences":
      return { theme: "dark" };
    case "validate_flow_document":
      // FGV-FR-02 / FLO-FR-46: the backend judges a Flow body before the canvas
      // renders it. The rules themselves are covered by the Rust suite.
      return { valid: true, violations: [] };
    case "load_artifact_contents_by_id":
      return { body: "# heading\n", checksum: "ck1" };
    case "save_artifact_contents":
      return { checksum: "ck-saved" };
    case "list_installed_plugins":
    case "list_agent_adapters":
      return [];
    case "list_tasks":
      return { folders: [], tasks: [] };
    // DRS-FR-06: `create_task` hands back the record *and* the one Markdown
    // file the task was created holding, which the tab opens on.
    case "create_task":
      return {
        task: {
          id: "d1",
          name: "Untitled",
          promptPath: "Untitled.md",
          status: "active",
          createdAt: "2026-07-31T10:00:00Z",
          updatedAt: "2026-07-31T10:00:00Z",
        },
        file: "Untitled.md",
      };
    case "open_task":
    case "rename_task":
    case "set_task_status":
      return {
        id: "d1",
        name: "Untitled",
        promptPath: "Untitled.md",
        status: "active",
        createdAt: "2026-07-31T10:00:00Z",
        updatedAt: "2026-07-31T10:00:00Z",
      };
    case "list_task_files":
      return [{ path: "Untitled.md", name: "Untitled.md", nodeKind: "file" }];
    case "load_task_file_contents":
      return { body: "", checksum: "c0" };
    case "save_task_file_contents":
      return { checksum: "c1" };
    case "search_tasks":
      return [];
    case "open_factory_discussion":
      return emptyConversation();
    default:
      return undefined;
  }
}

beforeEach(() => {
  busHandlers = {};
  refreshListeners();
  listenMock.mockClear();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => defaultInvoke(cmd, args));
  // Both records are cached at module scope; reset them so one test's
  // persisted state is not served to the next.
  resetAppPreferencesCache();
  resetLayoutPreferencesCache();
  isFullscreenMock.mockClear();
  isFullscreenMock.mockResolvedValue(false);
  setFullscreenMock.mockClear();
  setFullscreenMock.mockResolvedValue(undefined);
  vi.stubGlobal("matchMedia", vi.fn().mockReturnValue({ matches: true }));
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

async function enterIde() {
  // The picker is the startup surface; open a recent to reach the IDE shell.
  const recent = await screen.findByText("acme");
  await userEvent.click(recent);
  await screen.findByRole("button", { name: "Settings" });
}

// Fire a captured menu event the way the backend's `on_menu_event` -> `emit`
// would, wrapped in act() because the handler updates React state.
async function fireMenu(event: string) {
  await act(async () => {
    listeners[event]?.({ payload: null });
  });
}

/** Artifact ids written so far, in write order. */
const savedIds = () =>
  invokeMock.mock.calls
    .filter((c) => c[0] === "save_artifact_contents")
    .map((c) => (c[1] as { id: string }).id);

/**
 * Open an artifact from the Library and leave it with an unsaved edit, made the
 * way a user would: through the Editor's raw-Markdown surface, which is a plain
 * textarea (the WYSIWYG surface needs a full Tiptap interaction to type into).
 */
async function openAndEdit(name: string, text: string) {
  await userEvent.click(await screen.findByText(name));
  await userEvent.click(
    await screen.findByRole("button", { name: "Edit as Markdown source" }),
  );
  const source = await screen.findByLabelText("Markdown source");
  await userEvent.type(source, text);
}

/** Two artifacts open in Editor tabs, both dirty, with b.md the active tab. */
async function openTwoDirtyArtifacts() {
  await openAndEdit("a.md", " a-edit");
  await openAndEdit("b.md", " b-edit");
}

/**
 * Put down every rest armed by the edits above, so the only write that can
 * follow is the one the menu item performs.
 *
 * A test about Save's *scope* must not also be a test about whether it outran
 * the artifacts writing themselves (EDT-FR-70): leave the rests running and
 * "a.md was not written" holds only while the test finishes inside 700ms of the
 * keystroke. Cancelling costs the assertion nothing — Save writes because the
 * buffer is dirty, not because a rest was pending.
 */
function stillTheRests() {
  cancelAllScheduledWrites();
}

describe("File menu wiring (SNV-FR-23..26)", () => {
  it("subscribes to every File-menu event exactly once on mount, and detaches on unmount", async () => {
    const { unmount } = render(<App />);
    await screen.findByText("acme");
    await waitFor(() => {
      expect(listeners["menu:new-file"]).toBeTypeOf("function");
      expect(listeners["menu:new-folder"]).toBeTypeOf("function");
      expect(listeners["menu:new-artifact"]).toBeTypeOf("function");
      expect(listeners["menu:save"]).toBeTypeOf("function");
      expect(listeners["menu:save-all"]).toBeTypeOf("function");
      expect(listeners["menu:close-project"]).toBeTypeOf("function");
      // PJT-FR-PILG: New Tab opens the Project picker over this window.
      expect(listeners["menu:new-tab"]).toBeTypeOf("function");
      expect(listeners["menu:exit-requested"]).toBeTypeOf("function");
      expect(listeners["menu:find"]).toBeTypeOf("function");
      expect(listeners["menu:find-replace"]).toBeTypeOf("function");
      // ABT-FR-KMVD: the About entry, offered with or without a project.
      expect(listeners["menu:about"]).toBeTypeOf("function");
    });
    // Exactly one subscription per menu event — proving the latest-ref pattern
    // subscribes once and does not re-register per render. (The shell also
    // watches "artifact changed externally"; that is not a menu channel.)
    const menuEvents = listenMock.mock.calls
      .map((c) => c[0] as string)
      .filter((e) => e.startsWith("menu:"));
    expect(menuEvents).toEqual([
      // PJT-FR-PILG: the project tab layer listens for New Tab before the shell.
      "menu:new-tab",
      // SNV-FR-LVDP: the Zoom submenu of the Window menu.
      "menu:zoom-in",
      "menu:zoom-out",
      "menu:zoom-reset",
      "menu:zoom-set",
      "menu:new-file",
      "menu:new-folder",
      "menu:new-artifact",
      "menu:save",
      "menu:save-all",
      "menu:move-project",
      "menu:close-project",
      "menu:exit-requested",
      // SNV-FR-43: the Edit menu's two Editor-scoped find channels.
      "menu:find",
      "menu:find-replace",
      "menu:about",
      // DGN-FR-LJMU: Help -> Diagnostics.
      "menu:diagnostics",
    ]);

    unmount();
    // A hook that unlistens when its subscription promise settles does so a
    // moment after the unmount, so the test waits for that state.
    await waitFor(() => expect(listeners).toEqual({}));
  });

  it("SNV-FR-IPCN, STB-FR-LBHP, EZM-FR-JGRP: on the Dashboard the Zoom items are disabled and the status bar shows the inert Zoom", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    render(<App />);
    await enterIde();
    expect(await screen.findByTestId("zoom-inert")).toHaveTextContent("Zoom");
    await waitFor(() => {
      const pushes = invokeMock.mock.calls.filter((c) => c[0] === "set_zoom_menu_state");
      expect(pushes[pushes.length - 1]?.[1]).toMatchObject({ level: 100, enabled: false });
    });
    // SNV-FR-IPCN: an item that comes anyway changes nothing.
    await fireMenu("menu:zoom-in");
    expect(document.documentElement.style.getPropertyValue("--editor-zoom")).not.toBe("1.1");
    // SDV-FR-CWGF: a document view is a zoom region over each tab.
    act(() =>
      openSurfaceDocument({ surfaceId: "s", componentId: "root", title: "T", source: "x" }, null),
    );
    await waitFor(() => {
      const pushes = invokeMock.mock.calls.filter((c) => c[0] === "set_zoom_menu_state");
      expect(pushes[pushes.length - 1]?.[1]).toMatchObject({ enabled: true });
    });
    act(() => resetSurfaceDocumentForTest());
    vi.restoreAllMocks();
  });

  it("NFI-FR-06, NFW-FR-06, NTA-FR-07, SNV-FR-24: New File, New Folder, and New Artifact each open their own window at the project root, and create nothing", async () => {
    render(<App />);
    await enterIde();
    const onlyDialog = async (title: string) => {
      await waitFor(() => {
        const open = screen.getAllByRole("dialog");
        expect(open).toHaveLength(1);
        expect(within(open[0]).getByText(title)).toBeInTheDocument();
      });
      return within(screen.getByRole("dialog"));
    };

    await fireMenu("menu:new-file");
    const file = await onlyDialog("New File");
    expect(file.getByLabelText("Location")).toHaveValue("");
    expect(file.getByLabelText("Name")).toHaveValue("");
    // NFI-FR-03: nothing a plain file has no use for.
    expect(file.queryByLabelText("Artifact Type")).not.toBeInTheDocument();
    expect(file.queryByLabelText("Content")).not.toBeInTheDocument();
    expect(file.queryByText("AI prompt")).not.toBeInTheDocument();
    expect(invokeMock.mock.calls.some((c) => c[0] === "create_file")).toBe(false);

    await fireMenu("menu:new-folder");
    const folder = await onlyDialog("New Folder");
    expect(folder.getByLabelText("Parent Folder")).toHaveValue("");
    expect(folder.getByLabelText("Name")).toHaveValue("");
    expect(folder.getByLabelText("Artifact Type")).toHaveValue("");

    await fireMenu("menu:new-artifact");
    const artifact = await onlyDialog("New Artifact");
    expect(artifact.getByLabelText(/^Location/)).toHaveValue("");
    expect(artifact.getByLabelText(/^Name/)).toHaveValue("");
    expect(artifact.getByLabelText(/^Artifact Type/)).toHaveValue("");
    // NTA-FR-14: no task, and no New Artifact tab. The Tasks panel alone
    // creates a task (DRP-FR-06, DRP-FR-26).
    expect(invokeMock.mock.calls.some((c) => c[0] === "create_task")).toBe(
      false,
    );
    expect(
      screen.queryByRole("button", { name: "Task actions" }),
    ).not.toBeInTheDocument();
  });

  // NFI-FR-14: a rejected creation keeps the window open with its
  // inputs intact, opens no tab, and shows the error inline.
  it("NFI-FR-14: a collision keeps the window open with its inputs intact and opens no tab", async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "create_file") throw "already exists: package.json";
      return defaultInvoke(cmd, args);
    });
    render(<App />);
    await enterIde();

    await fireMenu("menu:new-file");
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "package.json");
    await userEvent.click(within(dialog).getByText("Create"));

    await waitFor(() =>
      expect(within(dialog).getByRole("alert")).toHaveTextContent(
        "already exists: package.json",
      ),
    );
    // Still open, name intact, and no tab was opened for the file that was never
    // created.
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Name")).toHaveValue("package.json");
    expect(
      within(screen.getByTestId("tabstrip")).queryByText("package.json"),
    ).not.toBeInTheDocument();
  });

  it("OVW-FR-02, PST-FR-14, ASC-FR-14, SNV-FR-25: Close project returns to the Project picker and tears the backend down", async () => {
    render(<App />);
    await enterIde();
    // Precondition: the IDE shell is mounted (the activity bar exists).
    expect(
      screen.getByRole("button", { name: "Settings" }),
    ).toBeInTheDocument();

    await fireMenu("menu:close-project");

    // Back on the picker; the main shell is gone (OVW-FR-02).
    expect(await screen.findByTestId("picker-left")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Settings" }),
    ).not.toBeInTheDocument();
    // SNV-FR-25 / EDT-FR-33: the frontend drives the teardown, after it had the
    // chance to write the pending Editor changes.
    await waitFor(() =>
      expect(invokeMock.mock.calls.some((c) => c[0] === "close_project")).toBe(true),
    );
  });

  // SNV-FR-26 / EDT-FR-33: the held quit is answered once the frontend has
  // written its pending changes.
  it("SNV-FR-26: Exit releases the held quit after flushing", async () => {
    render(<App />);
    await enterIde();

    await fireMenu("menu:exit-requested");

    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("finish_exit", { proceed: true }),
    );
  });

  // SNV-FR-28, DFV-FR-05 / SNV-FR-30: with a project freshly open — Dashboard focused,
  // nothing edited — neither Save nor Save All has anything to act on, and the
  // shell says so to the native menu. A greyed item is what makes its
  // accelerator inert, so this is also what makes ⌘S a no-op here.
  it("SNV-FR-28, DFV-FR-05/29: reports both save items greyed out and writes nothing while nothing is unsaved", async () => {
    render(<App />);
    await enterIde();

    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_save_menu_state", {
        save: false,
        saveAll: false,
      }),
    );
    // Every push so far agrees — nothing has been edited, so no call may have
    // claimed either item was available.
    const states = invokeMock.mock.calls
      .filter((c) => c[0] === "set_save_menu_state")
      .map((c) => c[1]);
    expect(states.every((s) => s && !(s as { save: boolean }).save)).toBe(true);
    expect(
      states.every((s) => s && !(s as { saveAll: boolean }).saveAll),
    ).toBe(true);

    // An item that comes anyway writes nothing, and the shell stays mounted.
    await fireMenu("menu:save");
    await fireMenu("menu:save-all");
    expect(savedIds()).toEqual([]);
    expect(
      screen.getByRole("button", { name: "Settings" }),
    ).toBeInTheDocument();
  });

  // SNV-FR-28, SNV-FR-29 / SNV-FR-30, SNV-FR-31: the two channels differ in scope, driven end to end
  // from the Tauri event through the shell to the write. This is what catches a
  // Save ↔ Save All swap in the wiring: with only the "nothing unsaved" case
  // above, both handlers are no-ops and a swap passes unnoticed.
  it("SNV-FR-28, SNV-FR-29/28: Save writes the active tab alone; Save All writes everything", async () => {
    render(<App />);
    await enterIde();
    await openTwoDirtyArtifacts();
    stillTheRests();

    // b.md is the active tab (opened last).
    await fireMenu("menu:save");
    await waitFor(() => expect(savedIds()).toEqual(["b.md"]));

    await fireMenu("menu:save-all");
    await waitFor(() => expect(savedIds()).toEqual(["b.md", "a.md"]));
  });

  // SNV-FR-28, DFV-FR-05, second clause: ⌘S on a tab that owns nothing savable writes
  // nothing — even while another tab is sitting on unsaved changes.
  it("SNV-FR-28, DFV-FR-05: Save writes nothing from a Dashboard tab, dirty artifact or not", async () => {
    render(<App />);
    await enterIde();
    await openAndEdit("a.md", " edit");
    stillTheRests();

    await userEvent.click(screen.getByTitle("Dashboard"));
    await fireMenu("menu:save");

    expect(savedIds()).toEqual([]);
    // Save All is still on offer, though — its scope is the session, not the
    // active tab (SNV-FR-30).
    await fireMenu("menu:save-all");
    await waitFor(() => expect(savedIds()).toEqual(["a.md"]));
  });

  // SNV-FR-28 / EDT-FR-34 / EDT-FR-70: the menu Save brings the artifact's own
  // pending write forward, exactly once — and it writes whatever the buffer
  // holds, an emptied one included, with nothing standing in the way.
  it("SNV-FR-28, EDT-FR-34, EDT-FR-70: ⌘S brings the pending write forward, emptied buffer and all", async () => {
    render(<App />);
    await enterIde();
    await userEvent.click(await screen.findByText("a.md"));
    await userEvent.click(
      await screen.findByRole("button", { name: "Edit as Markdown source" }),
    );
    await userEvent.clear(await screen.findByLabelText("Markdown source"));

    await fireMenu("menu:save");

    await waitFor(() => expect(savedIds()).toEqual(["a.md"]));
    expect(screen.queryByRole("dialog")).toBeNull();
    // EDT-FR-70: the schedule is spent, so the rest firing behind the Save does
    // not write the same buffer a second time.
    await letWriteLand();
    expect(savedIds()).toEqual(["a.md"]);
  });

  it("SNV-FR-27, SNV-FR-39: a full-screen Close project leaves full-screen for the picker and keeps the preference, so a reopening mounts full-screen again", async () => {
    // The user worked full-screen, so the preference is persisted set — that is
    // what must survive the trip through the picker (SNV-FR-27).
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "load_app_preferences")
        return { theme: "dark", mainWindowFullscreen: true };
      return defaultInvoke(cmd, args);
    });
    isFullscreenMock.mockResolvedValue(true);

    render(<App />);
    await enterIde();
    // Ignore the chrome calls of the startup picker.
    setFullscreenMock.mockClear();
    await fireMenu("menu:close-project");
    // The picker is a normal, fixed-size, centered window (SNV-FR-27).
    await waitFor(() =>
      expect(setFullscreenMock).toHaveBeenCalledWith(false),
    );
    expect(await screen.findByTestId("picker-left")).toBeInTheDocument();
    // That exit is not a decision of the user, so the preference stays set.
    expect(
      invokeMock.mock.calls.filter((c) => c[0] === "save_app_preferences"),
    ).toHaveLength(0);

    // The window is windowed now that the picker has it.
    isFullscreenMock.mockResolvedValue(false);
    setFullscreenMock.mockClear();

    // Reopen the same project from the picker.
    await userEvent.click(await screen.findByText("acme"));
    await screen.findByRole("button", { name: "Settings" });

    await waitFor(() =>
      expect(setFullscreenMock).toHaveBeenCalledWith(true),
    );
  });
});
