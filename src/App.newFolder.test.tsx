/**
 * New Folder modal wiring (NFW-new-folder.md), end to end through the shell.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import App from "./App";
import { resetAppPreferencesCache } from "./state/appPreferences";
import { resetLayoutPreferencesCache } from "./state/layoutPreferences";
import { selectorValue } from "./test/selectors";
import type { TreeNode } from "./types";
import { resetPanelReveals } from "./state/panelReveal";
import { TREE_COMMANDS, treeCommand } from "./test/treeCommands";
import {
  createDraftFromPanel,
  defaultInvoke,
  enterIde,
  resetAppFixture,
} from "./test/appFixtures";

const invokeMock = vi.fn();
const confirmMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
// The Library panel (mounted in the IDE) subscribes to the backend
// `"project tree changed"` event, and the File menu reaches the frontend via
// Tauri events. Stub the event bus with a capturing registry so the real Tauri
// runtime is never required and tests can fire menu events deterministically.
const { eventHandlers } = vi.hoisted(() => ({
  eventHandlers: {} as Record<
    string,
    Array<(e: { payload?: unknown }) => void>
  >,
}));
const { emitMock } = vi.hoisted(() => ({ emitMock: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  // SWN-FR-01: three windows now, so this window both announces and listens.
  emit: (...args: unknown[]) => emitMock(...args),
  listen: vi.fn(
    async (name: string, handler: (e: { payload?: unknown }) => void) => {
      (eventHandlers[name] ??= []).push(handler);
      return () => {
        eventHandlers[name] = (eventHandlers[name] ?? []).filter(
          (h) => h !== handler,
        );
      };
    },
  ),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
vi.mock("@tauri-apps/api/window", () => {
  class LogicalSize {
    constructor(
      public width: number,
      public height: number,
    ) {}
  }
  const win = {
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
    maximize: async () => {},
    outerSize: async () => ({ width: 1440, height: 900 }),
    onResized: async () => () => {},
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
function fireBusEvent(name: string, payload?: unknown) {
  for (const h of [...(eventHandlers[name] ?? [])]) h({ payload });
}

beforeEach(() => {
  // Module-level, like the preferences cache: reveal nonces are minted from
  // one counter for the app's life, so a suite that does not reset finds its
  // first request already consumed by the previous one.
  resetPanelReveals();
  resetAppFixture();
  invokeMock.mockReset();
  invokeMock.mockImplementation(
    async (cmd: string, args?: Record<string, unknown>) =>
      defaultInvoke(cmd, args),
  );
  // The app-preferences record is cached at module scope for the application's
  // life (so a theme write can carry the full-screen flag through, GSS-FR-20).
  // Reset it between tests, or the first test's persisted theme is served to
  // every later one.
  resetAppPreferencesCache();
  resetLayoutPreferencesCache();
  confirmMock.mockReset();
  emitMock.mockReset();
  for (const k in eventHandlers) delete eventHandlers[k];
  vi.stubGlobal("confirm", confirmMock);
  vi.stubGlobal("matchMedia", vi.fn().mockReturnValue({ matches: true }));
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("New Folder modal wiring (NFW-FR-09 / NFW-FR-11 / NFW-FR-01)", () => {
  // A tree with a typed folder (`specifications`, folder-scope `spec` per
  // ASC-FR-18), an empty untyped folder the default lens hides, and a top-level
  // artifact so the Library has something to render before anything is created.
  function treeWithFolders(): TreeNode & { children: TreeNode[] } {
    return {
      id: "",
      name: "",
      path: "",
      nodeKind: "folder",
      hasArtifacts: true,
      children: [
        {
          id: "specifications",
          name: "specifications",
          path: "specifications",
          nodeKind: "folder",
          hasArtifacts: true,
          artifactType: "spec",
          typeSource: "assigned",
          children: [
            {
              id: "specifications/spec-a.md",
              name: "spec-a.md",
              path: "specifications/spec-a.md",
              nodeKind: "file",
              artifactType: "spec",
              typeSource: "inherited",
            },
          ],
        },
        {
          id: "AGENTS.md",
          name: "AGENTS.md",
          path: "AGENTS.md",
          nodeKind: "file",
          artifactType: "agent",
          typeSource: "inferred",
        },
      ],
    };
  }

  it("NFW-FR-09, NFW-FR-10, NFW-FR-11, LIB-FR-18: Create invokes create_folder and closes the modal, and the folder is revealed and selected, collapsed, with the lens relaxed and no tab", async () => {
    // The end-to-end reveal: the creation returns the node, the watcher-driven
    // reload brings it into the tree, and the Library then relaxes the lens that
    // would have hidden an untyped empty folder and selects the row.
    let created = false;
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (TREE_COMMANDS.has(cmd)) {
        const tree = treeWithFolders();
        if (created) {
          tree.children.push({
            id: "notes-inbox",
            name: "notes-inbox",
            path: "notes-inbox",
            nodeKind: "folder",
            hasArtifacts: false,
            children: [],
          });
        }
        return treeCommand(cmd, args, tree);
      }
      if (cmd === "create_folder") {
        created = true;
        return {
          id: "notes-inbox",
          name: "notes-inbox",
          path: "notes-inbox",
          nodeKind: "folder",
          hasArtifacts: false,
          children: [],
        };
      }
      return defaultInvoke(cmd, args);
    });

    render(<App />);
    await enterIde();
    // Under the default All Artifacts lens the folder is not there yet.
    expect(screen.queryByText("notes-inbox")).not.toBeInTheDocument();

    fireBusEvent("menu:new-folder");
    let dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "notes-inbox");
    await userEvent.click(within(dialog).getByRole("button", { name: /Create/ }));
    await waitFor(() =>
      expect(
        invokeMock.mock.calls.some(
          (c) =>
            c[0] === "create_folder" &&
            c[1]?.name === "notes-inbox" &&
            c[1]?.location === null &&
            c[1]?.artifactType === null,
        ),
      ).toBe(true),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );

    // The watcher announces the new folder; the Library reloads and reveals it.
    fireBusEvent("project-tree-changed", { changeCount: 1 });

    const row = await waitFor(() => {
      const el = screen.getByText("notes-inbox").closest(".tree-row");
      expect(el).not.toBeNull();
      return el!;
    });
    await waitFor(() => expect(row).toHaveAttribute("data-selected", "true"));
    // LIB-FR-18: the lens was relaxed because All Artifacts would have hidden it.
    expect(selectorValue("Filter by type")).toBe("files");
    // NFW-FR-11: collapsed — the node itself was never expanded — and no tab.
    // The new folder holds nothing, so it shows no caret (LIB-FR-JZNT), and
    // no row waits for its children under it.
    expect(row.querySelector(".tree-row__caret")?.children.length ?? 0).toBe(0);
    expect(document.querySelector(".tree-row--loading")).toBeNull();
    expect(
      invokeMock.mock.calls.filter((c) => c[0] === "open_artifact_by_id"),
    ).toEqual([]);
    dialog = screen.queryByRole("dialog") as HTMLElement;
    expect(dialog).toBeNull();
  });

  it("NFW-FR-10, NFW-FR-11, LIB-FR-09: the chosen artifact type goes with the creation, and the typed folder is revealed under All Artifacts with no lens change", async () => {
    let created = false;
    const typedNode: TreeNode = {
      id: "scenarios",
      name: "scenarios",
      path: "scenarios",
      nodeKind: "folder",
      hasArtifacts: true,
      artifactType: "scenario",
      typeSource: "assigned",
      children: [],
    };
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (TREE_COMMANDS.has(cmd)) {
        const tree = treeWithFolders();
        if (created) tree.children.push({ ...typedNode });
        return treeCommand(cmd, args, tree);
      }
      if (cmd === "create_folder") {
        created = true;
        return { ...typedNode };
      }
      return defaultInvoke(cmd, args);
    });

    render(<App />);
    await enterIde();

    fireBusEvent("menu:new-folder");
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "scenarios");
    await userEvent.selectOptions(
      within(dialog).getByLabelText("Artifact Type"),
      "scenario",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: /Create/ }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      invokeMock.mock.calls.some(
        (c) => c[0] === "create_folder" && c[1]?.artifactType === "scenario",
      ),
    ).toBe(true);

    fireBusEvent("project-tree-changed", { changeCount: 1 });

    const row = await waitFor(() => {
      const el = screen.getByText("scenarios").closest(".tree-row");
      expect(el).not.toBeNull();
      return el!;
    });
    await waitFor(() => expect(row).toHaveAttribute("data-selected", "true"));
    // A folder-scope assignment makes it visible under All Artifacts already, so
    // the lens the user chose is left alone (LIB-FR-09 / LIB-FR-18).
    expect(selectorValue("Filter by type")).toBe("artifacts");
    // LIB-FR-08: and it wears the type it carries.
    expect(row.querySelector(".chip-type")).toHaveAttribute(
      "data-type",
      "scenario",
    );
  });

  it("LCM-FR-09, NFW-FR-07: the Library context-menu entry seeds an editable parent and no type, and a folder created inside a typed folder is visible under All Artifacts without a lens change", async () => {
    // The end-to-end shape of creation-time type inheritance: the backend records
    // the parent's type on the new subfolder, so it arrives already typed and the
    // default lens shows it — rather than the user creating a folder inside their
    // Prompt folder and watching it vanish.
    let created = false;
    const inherited: TreeNode = {
      id: "prompts/drafts",
      name: "drafts",
      path: "prompts/drafts",
      nodeKind: "folder",
      hasArtifacts: true,
      artifactType: "prompt",
      typeSource: "assigned",
      children: [],
    };
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (TREE_COMMANDS.has(cmd)) {
        const prompts: TreeNode = {
          id: "prompts",
          name: "prompts",
          path: "prompts",
          nodeKind: "folder",
          hasArtifacts: true,
          artifactType: "prompt",
          typeSource: "assigned",
          children: created ? [{ ...inherited }] : [],
        };
        return treeCommand(cmd, args, {
          id: "",
          name: "",
          path: "",
          nodeKind: "folder",
          hasArtifacts: true,
          children: [prompts],
        });
      }
      if (cmd === "create_folder") {
        created = true;
        return { ...inherited };
      }
      if (cmd === "load_library_panel_state") {
        return {
          expandedPaths: ["prompts"],
          artifactTypeFilter: "all_artifacts",
          textFilter: "",
        };
      }
      return defaultInvoke(cmd, args);
    });

    render(<App />);
    await enterIde();
    await screen.findByText("prompts");

    // Create the subfolder with the Artifact Type left unset.
    const { fireEvent } = await import("@testing-library/react");
    fireEvent.contextMenu(screen.getByText("prompts"));
    fireEvent.click(
      within(document.querySelector(".menu") as HTMLElement).getByText(
        "New Folder",
      ),
    );
    const dialog = await screen.findByRole("dialog");
    const parent = within(dialog).getByLabelText("Parent Folder");
    expect(parent).toHaveValue("prompts");
    expect(parent).toBeEnabled();
    // The type of the parent folder does not seed the type of the new folder.
    expect(within(dialog).getByLabelText("Artifact Type")).toHaveValue("");
    await userEvent.type(within(dialog).getByLabelText("Name"), "drafts");
    await userEvent.click(within(dialog).getByRole("button", { name: /Create/ }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );

    fireBusEvent("project-tree-changed", { changeCount: 1 });

    const row = await waitFor(() => {
      const el = screen.getByText("drafts").closest(".tree-row");
      expect(el).not.toBeNull();
      return el!;
    });
    // Visible under the default lens, wearing the inherited type, with the lens
    // untouched — no relaxation was needed (LIB-FR-08 / LIB-FR-09 / LIB-FR-18).
    expect(selectorValue("Filter by type")).toBe("artifacts");
    expect(row.querySelector(".chip-type")).toHaveAttribute("data-type", "prompt");
    await waitFor(() => expect(row).toHaveAttribute("data-selected", "true"));
  });

  it("NFW-FR-13: a backend create_folder rejection is shown inline and keeps the modal open", async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      const read = treeCommand(cmd, args, treeWithFolders());
      if (read) return read;
      if (cmd === "create_folder") throw "already exists: drafts";
      return defaultInvoke(cmd, args);
    });

    render(<App />);
    await enterIde();

    fireBusEvent("menu:new-folder");
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "drafts");
    await userEvent.click(within(dialog).getByRole("button", { name: /Create/ }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "already exists: drafts",
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  // NFW-FR-04 / NFW NFR: the parent list comes from one search of the
  // project index, and a list that is not stale opens the window with no call.
  it("NFW-FR-02, NFW-FR-04: populates the parent list from one folder search, and a second open is fresh and reads nothing", async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      const read = treeCommand(cmd, args, treeWithFolders());
      if (read) return read;
      return defaultInvoke(cmd, args);
    });

    render(<App />);
    await enterIde();
    await screen.findByText("specifications");

    // NFW-FR-04 / NFI-FR-04: one folder search of the project index fills
    // the list; no folder of the disk is walked.
    const folderSearches = () =>
      invokeMock.mock.calls.filter(
        (c) => c[0] === "search_project_paths" && c[1]?.kind === "folder",
      );

    fireBusEvent("menu:new-folder");
    let dialog = await screen.findByRole("dialog");
    await waitFor(() => {
      const parent = within(dialog).getByLabelText("Parent Folder") as HTMLSelectElement;
      expect(Array.from(parent.options).map((o) => o.value)).toEqual(["", "specifications"]);
    });
    expect(folderSearches()).toEqual([
      ["search_project_paths", { text: "", kind: "folder", limit: null }],
    ]);

    // With no tree change since, a second open reads nothing. The window is
    // unmounted while closed, so nothing of the first attempt survives.
    await userEvent.type(within(dialog).getByLabelText("Name"), "typed-here");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    fireBusEvent("menu:new-folder");
    dialog = await screen.findByRole("dialog");
    expect(
      Array.from(
        (within(dialog).getByLabelText("Parent Folder") as HTMLSelectElement).options,
      ).map((o) => o.value),
    ).toEqual(["", "specifications"]);
    expect(within(dialog).getByLabelText("Name")).toHaveValue("");
    expect(folderSearches()).toHaveLength(1);
  });

  it("NTA-FR-01, NFW-FR-01: the New Folder modal and the search overlay close each other, and the project switcher dropdown closes the modal", async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      const read = treeCommand(cmd, args, treeWithFolders());
      if (read) return read;
      return defaultInvoke(cmd, args);
    });

    render(<App />);
    await enterIde();

    // Overlay → modal.
    await userEvent.click(
      screen.getByPlaceholderText("Search artifacts, flows, runs…"),
    );
    expect(document.querySelector(".search-overlay")).toBeInTheDocument();
    fireBusEvent("menu:new-folder");
    await screen.findByRole("dialog");
    expect(document.querySelector(".search-overlay")).not.toBeInTheDocument();

    // Modal → overlay.
    await userEvent.click(
      screen.getByPlaceholderText("Search artifacts, flows, runs…"),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );

    // The top-chrome dropdowns stay reachable by keyboard from a mounted modal.
    fireBusEvent("menu:new-folder");
    await screen.findByRole("dialog");
    const { fireEvent } = await import("@testing-library/react");
    fireEvent.click(screen.getByTestId("project-switcher"));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });
});
