/**
 * The update from main control in the top chrome
 * (`specifications/ui/UFM-update-from-main.md` UFM-FR-FPQD,
 * `specifications/ui/SNV-shell-navigation.md` SNV-FR-32).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";

import { TopChrome } from "./Shell";
import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import type { WorktreeEntry } from "../types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: async () => null }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setResizable: async () => {},
    setMaximizable: async () => {},
    setSize: async () => {},
    isMaximized: async () => false,
    unmaximize: async () => {},
  }),
  LogicalSize: class {},
}));

const ACTIVE: WorktreeEntry = {
  path: "/repo",
  name: "repo",
  branch: "feature",
  headShortHash: "abc1234",
  isDetached: false,
  isActive: true,
  isPrimary: true,
  isMissing: false,
  defaultGap: { defaultBranch: "main", defaultRef: "origin/main", behind: 12 },
};

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "get_active_worktree") return ACTIVE;
    if (cmd === "list_graduation_queue") return { projectKey: "p", runs: [] };
    if (cmd === "load_app_preferences") return { theme: "system", mainWindowFullscreen: false };
    if (cmd === "list_recent_projects") return [];
    if (cmd === "list_project_agents") return [];
    if (cmd === "list_agent_turns") return [];
    if (cmd === "get_upstream_sync_state") return null;
    return otherCommand(cmd);
  });
});

afterEach(cleanup);

describe("the update from main control in the chrome (SNV-FR-32)", () => {
  it("SNV-FR-32, UFM-FR-FPQD: the control follows the pull control and precedes Push", async () => {
    render(
      <TopChrome
        projectName="acme"
        projectPath="~/dev/acme"
        onSwitchProject={() => {}}
        onBeforeSwitchProject={async () => true}
        onOpenAnother={() => {}}
        onRequestMergeCommit={async () => null}
        onOpenChanges={() => {}}
        onOpenRun={() => {}}
        onOverlayOpening={() => {}}
        activeWorktree={ACTIVE}
        onSwitchWorktree={async () => ({ ok: true })}
        themePref="system"
        onSelectTheme={() => {}}
        searchOpen={false}
        setSearchOpen={() => {}}
        onOpenSearchResults={() => {}}
        onActivateSearchHit={() => {}}
        onRequestGithubToken={async () => false}
        onOpenGlobalSettings={() => {}}
        onOpenUpdateFromMain={() => {}}
        onOpenAgentInSettings={() => {}}
        onOpenProjectSettings={() => {}}
        agentsRosterOpen={false}
        setAgentsRosterOpen={() => {}}
        themeMenuOpen={false}
        setThemeMenuOpen={() => {}}
      />,
    );
    const control = await screen.findByTestId("update-from-main-control");
    const pull = screen.getByTestId("worktree-refresh");
    const push = screen.getByTestId("top-push");
    expect(pull.compareDocumentPosition(control) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(control.compareDocumentPosition(push) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});
