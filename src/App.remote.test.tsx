/** A project of a remote environment through the shell. */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import App from "./App";
import { resetAppPreferencesCache } from "./state/appPreferences";
import { resetEnvironmentsForTest } from "./state/environments";
import { resetLayoutPreferencesCache } from "./state/layoutPreferences";
import { resetPanelReveals } from "./state/panelReveal";
import { cancelAllScheduledWrites } from "./state/writeSchedule";
import { resetLogBufferForTest } from "./logging";
import { environment } from "./components/environments/testEnvironment";
import { setWindowProjectId } from "./api/invoke";
import { APP_TREE, defaultInvoke, enterIde, resetAppFixture } from "./test/appFixtures";
import { treeCommand } from "./test/treeCommands";
import type { TreeNode } from "./types";

const PROJECT = "remote://b01d/home/me/acme";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
const { eventHandlers } = vi.hoisted(() => ({
  eventHandlers: {} as Record<
    string,
    Array<(e: { payload?: unknown }) => void>
  >,
}));
vi.mock("@tauri-apps/api/event", () => ({
  emit: async () => {},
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

let inFlight: unknown[] = [];
/** The files that the index names. */
let tree: TreeNode = APP_TREE;

beforeEach(() => {
  inFlight = [];
  tree = APP_TREE;
  resetEnvironmentsForTest();
  resetPanelReveals();
  resetLogBufferForTest();
  resetAppFixture();
  invokeMock.mockReset();
  invokeMock.mockImplementation(
    async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "list_recent_projects":
          return [{ name: "acme", path: PROJECT, lastOpenedAt: "2026-05-15T10:00:00Z" }];
        case "open_project_at_path":
        case "resolve_project_at_path":
          return { name: "acme", path: PROJECT, activeWorktreePath: "/home/me/acme" };
        case "list_environments":
          return [environment()];
        case "list_ended_while_away":
          return [];
        case "list_in_flight_operations":
          return inFlight;
        default:
          return treeCommand(cmd, args, tree) || defaultInvoke(cmd, args);
      }
    },
  );
  resetAppPreferencesCache();
  resetLayoutPreferencesCache();
  for (const k in eventHandlers) delete eventHandlers[k];
  vi.stubGlobal("matchMedia", vi.fn().mockReturnValue({ matches: true }));
});

afterEach(() => {
  cleanup();
  cancelAllScheduledWrites();
  resetEnvironmentsForTest();
  setWindowProjectId(null);
  vi.unstubAllGlobals();
});

describe("a project of a remote environment", () => {
  it("RNU-FR-BACK: unsaved edits, the open tab, and the project stay after a reconnection", async () => {
    render(<App />);
    await enterIde();
    await userEvent.click(await screen.findByText("CHG-changes.md"));
    await userEvent.click(await screen.findByRole("button", { name: "Edit as Markdown source" }));
    await userEvent.type(await screen.findByLabelText("Markdown source"), " my edit");
    cancelAllScheduledWrites();
    // The index names this file no more, as where an agent removed it.
    tree = { ...APP_TREE, children: [] };
    const shell = screen.getByTestId("tabstrip");

    await act(async () => fireBusEvent("project-resynced", { projectId: PROJECT }));

    // The shell reads everything again, so it is a new one.
    await waitFor(() => expect(shell).not.toBeInTheDocument());
    const source = await screen.findByLabelText("Markdown source");
    expect((source as HTMLTextAreaElement).value).toContain(" my edit");
    expect(screen.getByRole("button", { name: /Build box/ })).toBeInTheDocument();
  });

  it("PJT-FR-RENV, RNU-FR-CLOS: closes at once while an agent works, because its work goes on", async () => {
    inFlight = [{ id: "op-1", kind: "agent", label: "Reply…", state: "running", sequence: 1 }];
    render(<App />);
    await enterIde();
    await screen.findByTestId("status-bar-progress");
    await act(async () => fireBusEvent("menu:close-project", null));
    await waitFor(() =>
      expect(invokeMock.mock.calls.map(([cmd]) => cmd)).toContain("close_project"),
    );
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});
