import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { BottomPanel } from "./BottomPanel";
import type { LayoutPreferences } from "../types";
import { makeQueue } from "../test/graduationFixtures";
import { otherCommand } from "../test/invokeMocks";
import { resetLogBufferForTest } from "../logging";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import { resetSectionRoutesForTest } from "../state/panelSection";

// RUN-FR-10: the Runs panel shows the section saved for the project, and saves
// the section the author picks.

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

const PROJECT = "/projects/acme";
let stored: LayoutPreferences | null;

beforeEach(() => {
  resetLogBufferForTest();
  resetLayoutPreferencesCache();
  resetSectionRoutesForTest();
  stored = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "load_layout_preferences") return stored;
    if (cmd === "save_layout_preferences") {
      stored = args?.preferences as LayoutPreferences;
      return undefined;
    }
    if (cmd === "list_graduation_queue") return makeQueue([]);
    return otherCommand(cmd);
  });
});

afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);
const saves = () =>
  calls("save_layout_preferences").map((c) => (c[1] as { preferences: LayoutPreferences }).preferences);

type Route = { runId: string; nonce: number } | null;

function ui(route: Route = null, projectKey: string | null = PROJECT) {
  return (
    <BottomPanel
      surface="runs"
      onHide={() => {}}
      activeEntity={null}
      onSwitchWorktree={async () => ({ ok: true })}
      canCheckOutBranches
      selectGraduationRun={route}
      projectKey={projectKey ?? undefined}
    />
  );
}

const tab = (name: string) => screen.getByRole("tab", { name });
const expectShown = async (name: string) =>
  waitFor(() => expect(tab(name)).toHaveAttribute("aria-selected", "true"));

describe("the saved Runs section (RUN-FR-10)", () => {
  it("RUN-FR-10: shows the saved section, and does not mount the graduation section first", async () => {
    stored = { runsSection: "output" };
    render(ui());
    await expectShown("Agent output");
    // The count of the section control reads the queue once; the graduation
    // section would read it again had it mounted.
    expect(calls("list_graduation_queue")).toHaveLength(1);
    expect(screen.queryByText("Nothing implementing")).not.toBeInTheDocument();
  });

  it("RUN-FR-10: shows graduation where no section is saved, or the saved value is not a section", async () => {
    stored = { runsSection: "timeline" };
    render(ui());
    expect(await screen.findByText("Nothing implementing")).toBeInTheDocument();
    expect(tab("Implementation")).toHaveAttribute("aria-selected", "true");
  });

  it("RUN-FR-10: a picked section is merged into the layout record, and the restore writes nothing", async () => {
    stored = { bottomPanelSurface: "runs" };
    render(ui());
    await screen.findByText("Nothing implementing");
    expect(saves()).toHaveLength(0);

    await userEvent.click(tab("Agent output"));
    await waitFor(() =>
      expect(saves()).toEqual([{ bottomPanelSurface: "runs", runsSection: "output" }]),
    );
  });

  it("RUN-FR-10: the panel shown again restores the section the author picked", async () => {
    render(ui());
    await screen.findByText("Nothing implementing");
    await userEvent.click(tab("Agent output"));
    await waitFor(() => expect(saves()).toHaveLength(1));

    // The panel is hidden and shown again, and reads the stored record.
    cleanup();
    resetLayoutPreferencesCache();
    render(ui());
    await expectShown("Agent output");
  });

  it("RUN-FR-10, GRH-FR-ODLT: a route to a run selects graduation over the saved section, and is saved", async () => {
    stored = { runsSection: "output" };
    let release!: () => void;
    const answer = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "load_layout_preferences"
        ? new Promise((resolve) => (release = () => resolve(stored)))
        : answer(cmd, args),
    );
    render(ui({ runId: "run-1", nonce: 7 }));

    await act(async () => release());
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(tab("Implementation")).toHaveAttribute("aria-selected", "true");
    expect(stored?.runsSection).toBe("graduation");
  });

  it("RUN-FR-10: a route the panel already took does not move the section again when the panel mounts again", async () => {
    render(ui({ runId: "run-1", nonce: 7 }));
    await screen.findByText("Nothing implementing");
    await userEvent.click(tab("Agent output"));
    await waitFor(() => expect(stored?.runsSection).toBe("output"));

    // The shell still holds the old request when the panel is shown again.
    cleanup();
    render(ui({ runId: "run-1", nonce: 7 }));
    await expectShown("Agent output");

    // A new request routes again.
    cleanup();
    render(ui({ runId: "run-1", nonce: 8 }));
    await expectShown("Implementation");
  });

  it("RUN-FR-10, GRH-FR-ODLT: a new route while the panel shows selects graduation and saves it", async () => {
    stored = { runsSection: "output" };
    const { rerender } = render(ui());
    await expectShown("Agent output");

    rerender(ui({ runId: "run-1", nonce: 9 }));
    await expectShown("Implementation");
    await waitFor(() => expect(stored?.runsSection).toBe("graduation"));
  });

  it("RUN-FR-10, GIT-FR-SLKV: a Runs pick and a Git pick are both kept in the one record", async () => {
    const { rerender } = render(ui());
    await screen.findByText("Nothing implementing");
    await userEvent.click(tab("Agent output"));
    await waitFor(() => expect(stored?.runsSection).toBe("output"));

    rerender(
      <BottomPanel
        surface="git"
        onHide={() => {}}
        activeEntity={null}
        onSwitchWorktree={async () => ({ ok: true })}
        canCheckOutBranches
        projectKey={PROJECT}
      />,
    );
    await userEvent.click(await screen.findByRole("tab", { name: "Logs" }));
    await waitFor(() =>
      expect(stored).toEqual({ runsSection: "output", gitSection: "logs" }),
    );
  });

  it("RUN-FR-10: a layout record that cannot be read shows graduation", async () => {
    const answer = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "load_layout_preferences"
        ? Promise.reject(new Error("unreadable"))
        : answer(cmd, args),
    );
    render(ui());
    expect(await screen.findByText("Nothing implementing")).toBeInTheDocument();
  });

  it("RUN-FR-10: without a project key the panel reads and saves nothing", async () => {
    render(ui(null, null));
    await screen.findByText("Nothing implementing");
    await userEvent.click(tab("Agent output"));
    expect(tab("Agent output")).toHaveAttribute("aria-selected", "true");
    expect(calls("load_layout_preferences")).toHaveLength(0);
    expect(calls("save_layout_preferences")).toHaveLength(0);
  });
});
