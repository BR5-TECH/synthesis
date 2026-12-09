import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { Git } from "./Git";
import type { LayoutPreferences } from "../types";
import { otherCommand } from "../test/invokeMocks";
import { resetLogBufferForTest } from "../logging";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import { resetSectionRoutesForTest } from "../state/panelSection";

// GIT-FR-SLKV: the Git panel shows the section saved for the project, and
// saves the section the author picks.

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const PROJECT = "/projects/acme";
let stored: LayoutPreferences | null;
let failSaves: number;

beforeEach(() => {
  resetLogBufferForTest();
  resetLayoutPreferencesCache();
  resetSectionRoutesForTest();
  stored = null;
  failSaves = 0;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "load_layout_preferences") return stored;
    if (cmd === "save_layout_preferences") {
      if (failSaves > 0) {
        failSaves -= 1;
        throw new Error("disk full");
      }
      stored = args?.preferences as LayoutPreferences;
      return undefined;
    }
    if (cmd === "list_branches") return [];
    if (cmd === "list_commit_history") return { commits: [] };
    if (cmd === "get_upstream_sync_state")
      return { hasRemote: true, hasUpstream: true, ahead: 0, behind: 0 };
    return otherCommand(cmd);
  });
});

afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

const onSwitchWorktree = vi.fn(async () => ({ ok: true as const }));
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);
const saves = () =>
  calls("save_layout_preferences").map((c) => (c[1] as { preferences: LayoutPreferences }).preferences);

function panel(
  props: {
    projectKey?: string;
    selectBranch?: { branch: string; nonce: number } | null;
  } = { projectKey: PROJECT },
) {
  return render(
    <Git
      onSwitchWorktree={onSwitchWorktree}
      canCheckOutBranches
      onBranchSelected={() => {}}
      {...props}
    />,
  );
}

const tab = (name: string) => screen.getByRole("tab", { name });
const expectShown = async (name: string) =>
  waitFor(() => expect(tab(name)).toHaveAttribute("aria-selected", "true"));

describe("the saved Git section (GIT-FR-SLKV)", () => {
  it("GIT-FR-SLKV: shows the saved section, and does not load Commits first", async () => {
    stored = { gitSection: "branches" };
    panel();
    await expectShown("Branches");
    await screen.findByTestId("git-branches");
    expect(calls("list_commit_history")).toHaveLength(0);
  });

  it("GIT-FR-SLKV, GIT-FR-02: shows Commits where no section is saved", async () => {
    panel();
    await waitFor(() => expect(calls("list_commit_history")).toHaveLength(1));
    expect(tab("Commits")).toHaveAttribute("aria-selected", "true");
  });

  it("GIT-FR-SLKV: a saved value that is not a section shows Commits", async () => {
    stored = { gitSection: "wiki" };
    panel();
    await waitFor(() => expect(calls("list_commit_history")).toHaveLength(1));
    expect(tab("Commits")).toHaveAttribute("aria-selected", "true");
  });

  it("GIT-FR-SLKV: a picked section is merged into the layout record", async () => {
    stored = { bottomPanelSurface: "git" };
    panel();
    await waitFor(() => expect(calls("list_commit_history")).toHaveLength(1));

    await userEvent.click(tab("Logs"));
    await waitFor(() =>
      expect(saves()).toEqual([{ bottomPanelSurface: "git", gitSection: "logs" }]),
    );
  });

  it("GIT-FR-SLKV: the restore, and a pick of the section already saved, write nothing", async () => {
    stored = { gitSection: "logs" };
    panel();
    await expectShown("Logs");

    await userEvent.click(tab("Logs"));
    await userEvent.click(tab("Commits"));
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(saves()[0].gitSection).toBe("commits");
  });

  it("GIT-FR-SLKV: a failed save is written again on the next pick", async () => {
    failSaves = 1;
    panel();
    await waitFor(() => expect(calls("list_commit_history")).toHaveLength(1));

    await userEvent.click(tab("Logs"));
    await waitFor(() => expect(calls("save_layout_preferences")).toHaveLength(1));
    // The section stays on screen.
    expect(tab("Logs")).toHaveAttribute("aria-selected", "true");

    // The failed section is not taken as stored: a pick of it writes again.
    await userEvent.click(tab("Logs"));
    await waitFor(() => expect(saves()).toHaveLength(2));
    expect(stored?.gitSection).toBe("logs");
  });

  it("GIT-FR-SLKV: a layout record that cannot be read shows and loads Commits", async () => {
    const answer = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "load_layout_preferences"
        ? Promise.reject(new Error("unreadable"))
        : answer(cmd, args),
    );
    panel();
    await waitFor(() => expect(calls("list_commit_history")).toHaveLength(1));
    expect(tab("Commits")).toHaveAttribute("aria-selected", "true");
  });

  it("GIT-FR-SLKV, GIT-FR-FZMS: a route that comes before the read wins, and is saved", async () => {
    stored = { gitSection: "prs" };
    let release!: () => void;
    const answer = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "load_layout_preferences"
        ? new Promise((resolve) => (release = () => resolve(stored)))
        : answer(cmd, args),
    );
    panel({ projectKey: PROJECT, selectBranch: { branch: "main", nonce: 1 } });
    await screen.findByTestId("git-transfer-output");

    await act(async () => release());
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(tab("Logs")).toHaveAttribute("aria-selected", "true");
    expect(stored?.gitSection).toBe("logs");
  });

  it("GIT-FR-SLKV: without a project key the panel reads and saves nothing", async () => {
    panel({});
    await waitFor(() => expect(calls("list_commit_history")).toHaveLength(1));
    await userEvent.click(tab("Logs"));
    await screen.findByTestId("git-transfer-output");
    expect(calls("load_layout_preferences")).toHaveLength(0);
    expect(calls("save_layout_preferences")).toHaveLength(0);
  });
});
