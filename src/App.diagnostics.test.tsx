import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { listen } from "@tauri-apps/api/event";

import App from "./App";
import { treeCommand } from "./test/treeCommands";
import type { TreeNode } from "./types";
import { resetLogBufferForTest } from "./logging";
import { resetAppPreferencesCache } from "./state/appPreferences";
import { resetLayoutPreferencesCache } from "./state/layoutPreferences";
import { cancelAllScheduledWrites } from "./state/writeSchedule";

const listenMock = vi.mocked(listen);

// App-level wiring for Help -> Diagnostics (DGN-diagnostics.md). The entry is a
// native menu item whose activation reaches the frontend as the
// `menu:diagnostics` event. These tests fire it to assert the panel opens over
// the Project picker and over the main window, is one of the main window's
// mutually-exclusive overlays, and closes with its surface. The setup is the
// one of `App.about.test.tsx`.

const openUrlMock = vi.fn(async (_url: string) => {});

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
vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: (url: string) => openUrlMock(url),
}));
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
    case "list_recently_edited_artifacts":
      return [];
    case "list_drafts":
      return { folders: [], drafts: [] };
    // DRS-FR-06: `create_draft` hands back the record *and* the one Markdown
    // file the draft was created holding, which the tab opens on.
    case "create_draft":
      return {
        draft: {
          id: "d1",
          name: "Untitled",
          promptPath: "Untitled.md",
          status: "active",
          createdAt: "2026-07-31T10:00:00Z",
          updatedAt: "2026-07-31T10:00:00Z",
        },
        file: "Untitled.md",
      };
    case "open_draft":
    case "rename_draft":
    case "set_draft_status":
      return {
        id: "d1",
        name: "Untitled",
        promptPath: "Untitled.md",
        status: "active",
        createdAt: "2026-07-31T10:00:00Z",
        updatedAt: "2026-07-31T10:00:00Z",
      };
    case "list_draft_files":
      return [{ path: "Untitled.md", name: "Untitled.md", nodeKind: "file" }];
    case "load_draft_file_contents":
      return { body: "", checksum: "c0" };
    case "save_draft_file_contents":
      return { checksum: "c1" };
    case "search_drafts":
      return [];
    case "run_diagnostics":
      return [
        { id: "application", title: "Application", items: [{ label: "Version", value: "0.1.0", status: "info" }] },
      ];
    case "append_log_records":
      return undefined;
    default:
      // A command this test does not expect rejects (the test conventions).
      return Promise.reject(new Error(`unexpected command: ${cmd}`));
  }
}


beforeEach(() => {
  busHandlers = {};
  refreshListeners();
  listenMock.mockClear();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => defaultInvoke(cmd, args));
  resetLogBufferForTest();
  openUrlMock.mockClear();
  resetAppPreferencesCache();
  resetLayoutPreferencesCache();
  isFullscreenMock.mockClear();
  isFullscreenMock.mockResolvedValue(false);
  setFullscreenMock.mockClear();
  setFullscreenMock.mockResolvedValue(undefined);
  vi.stubGlobal("matchMedia", vi.fn().mockReturnValue({ matches: true }));
});

afterEach(() => {
  cancelAllScheduledWrites();
  cleanup();
  resetLogBufferForTest();
  vi.unstubAllGlobals();
});

async function enterIde() {
  await userEvent.click(await screen.findByText("acme"));
  await screen.findByRole("button", { name: "Settings" });
}

async function fireMenu(event: string) {
  await act(async () => {
    listeners[event]?.({ payload: null });
  });
}

// The commands sent so far, without the background log flush. The flush runs
// on its own timer, so it is not an operation of the panel.
function invokeCommands(): string[] {
  return invokeMock.mock.calls
    .map((call) => String(call[0]))
    .filter((cmd) => cmd !== "append_log_records");
}



const diagnosticsDialog = () => screen.queryByRole("dialog", { name: "Diagnostics" });

describe("Diagnostics panel", () => {
  it("DGN-FR-LJMU, DGN-FR-VFQL, PPK-FR-ZVRY: the Help entry opens the panel over the Project picker and leaves it unchanged", async () => {
    render(<App />);
    await screen.findByText("acme");
    const gitUrl = screen.getByPlaceholderText("git@github.com:org/repo.git");
    await userEvent.type(gitUrl, "https://example.com/repo.git");

    await fireMenu("menu:diagnostics");

    const dialog = await screen.findByRole("dialog", { name: "Diagnostics" });
    expect(dialog.closest(".app")).not.toBeNull();
    expect(await screen.findByText("0.1.0")).toBeInTheDocument();
    expect(invokeCommands()).toContain("run_diagnostics");
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(diagnosticsDialog()).toBeNull();
    expect(screen.getByPlaceholderText("git@github.com:org/repo.git")).toHaveValue("https://example.com/repo.git");
  });

  it("DGN-FR-PDEX: a second activation while the panel is open opens no second panel and runs nothing again", async () => {
    render(<App />);
    await screen.findByText("acme");
    await fireMenu("menu:diagnostics");
    await screen.findByText("0.1.0");

    await fireMenu("menu:diagnostics");

    expect(screen.getAllByRole("dialog", { name: "Diagnostics" })).toHaveLength(1);
    expect(invokeCommands().filter((c) => c === "run_diagnostics")).toHaveLength(1);
  });

  it("SNV-FR-MRGA, SNV-FR-56, DGN-FR-VFQL: in the main window, the panel closes another overlay and another overlay closes it", async () => {
    render(<App />);
    await enterIde();
    await fireMenu("menu:new-file");
    await screen.findByRole("dialog", { name: /new file/i });

    await fireMenu("menu:diagnostics");
    await screen.findByRole("dialog", { name: "Diagnostics" });
    expect(screen.queryByRole("dialog", { name: /new file/i })).toBeNull();

    await fireMenu("menu:about");
    await screen.findByRole("dialog", { name: "About Synthesis" });
    expect(diagnosticsDialog()).toBeNull();
  });

  it("DGN-FR-VFQL: while the panel is open a Find activation does nothing to the Editor behind it", async () => {
    render(<App />);
    await enterIde();
    await userEvent.click(await screen.findByText("a.md"));
    await screen.findByRole("button", { name: "Edit as Markdown source" });
    await fireMenu("menu:diagnostics");
    await screen.findByRole("dialog", { name: "Diagnostics" });

    await fireMenu("menu:find");
    expect(screen.queryByTestId("find-panel")).not.toBeInTheDocument();
  });

  it("DGN-FR-WGRD: the panel closes when the project closes and the picker returns", async () => {
    render(<App />);
    await enterIde();
    await fireMenu("menu:diagnostics");
    await screen.findByRole("dialog", { name: "Diagnostics" });

    await fireMenu("menu:close-project");

    await screen.findByText("acme");
    await waitFor(() => expect(diagnosticsDialog()).toBeNull());
  });
});

describe("Diagnostics panel lifetime", () => {
  it("DGN-FR-WGRD, DGN-FR-ENCK: a panel opened again runs the checks again and keeps no earlier result", async () => {
    render(<App />);
    await screen.findByText("acme");
    await fireMenu("menu:diagnostics");
    await screen.findByText("0.1.0");
    await userEvent.keyboard("{Escape}");
    expect(diagnosticsDialog()).toBeNull();

    let finish: (value: unknown) => void = () => {};
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) =>
      cmd === "run_diagnostics" ? new Promise((resolve) => (finish = resolve)) : defaultInvoke(cmd, args),
    );
    await fireMenu("menu:diagnostics");

    expect(await screen.findByText("Running checks…")).toBeInTheDocument();
    expect(screen.queryByText("0.1.0")).toBeNull();
    expect(invokeCommands().filter((c) => c === "run_diagnostics")).toHaveLength(2);
    await act(async () => finish([]));
  });
});
