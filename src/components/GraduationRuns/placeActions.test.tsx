/**
 * **Follow-up task** and **Open terminal** in the action row of a run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-FITU to
 * GRU-FR-TBXR).
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { resetLogBufferForTest } from "../../logging";
import { resetTerminalsForTest, terminalsSnapshot } from "../../state/terminals";
import { makeRun } from "../../test/graduationFixtures";
import { otherCommand } from "../../test/invokeMocks";
import { summary } from "../../test/streamFixtures";
import type { GraduationRun, TerminalTarget, WorkStreamSummary, WorktreeEntry } from "../../types";
import { RunActionRow } from "./actionRow";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

type Handler = (event: { payload: unknown }) => void;
let handlers: Array<[string, Handler]> = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: Handler) => {
    handlers.push([name, handler]);
    return Promise.resolve(() => {
      handlers = handlers.filter(([, h]) => h !== handler);
    });
  },
}));
const fire = (event: string) =>
  act(async () => {
    handlers.filter(([name]) => name === event).forEach(([, h]) => h({ payload: {} }));
  });

const invoked = vi.mocked(invoke);
const session = { id: "t-1", kind: "host_shell" };
const target = { kind: "work_stream", streamId: "w1" } as const;

let streams: WorkStreamSummary[] | Promise<WorkStreamSummary[]>;
let worktrees: WorktreeEntry[];
let targets: TerminalTarget[];
let createRefusal: unknown;

const worktree = (isActive: boolean): WorktreeEntry => ({
  path: "/repo/side",
  name: "side",
  branch: "feature",
  headShortHash: "abc1234",
  isDetached: false,
  isActive,
  isPrimary: false,
  isMissing: false,
});

beforeEach(() => {
  resetLogBufferForTest();
  resetTerminalsForTest();
  handlers = [];
  streams = [summary({ id: "w1" })];
  worktrees = [];
  targets = [
    {
      target,
      name: "editor work",
      isActiveWorktree: false,
      busyRunId: null,
      kinds: [{ kind: "agent_cli", vendor: "codex", runsIn: "host", available: true }],
    },
  ];
  createRefusal = null;
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    switch (command) {
      case "list_work_streams":
        return streams;
      case "list_worktrees_and_branches":
        return { repositoryRoot: "/repo", activeWorktreePath: "/repo", worktrees, branches: [] };
      case "list_terminal_targets":
        return targets;
      case "create_terminal":
        if (createRefusal) throw createRefusal;
        return session;
      default:
        return otherCommand(command);
    }
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const inStream = (over: Parameters<typeof makeRun>[2] = {}) =>
  makeRun("r1", "completed", {
    streamId: "w1",
    streamName: "editor work",
    workBackend: { kind: "cli", vendor: "codex" },
    ...over,
  });

function draw(run: GraduationRun = inStream(), { busy = false, offered = true } = {}) {
  const onFollowUp = vi.fn<(runId: string) => Promise<void>>(async () => {});
  const onOpenTerminal = vi.fn();
  render(
    <RunActionRow
      run={run}
      busy={busy}
      act={async () => true}
      onRestarted={() => {}}
      refusal={null}
      pressedRef={{ current: null }}
      openRestart={false}
      onRestartOpened={() => {}}
      places={offered ? { onFollowUp, onOpenTerminal } : undefined}
    />,
  );
  return { onFollowUp, onOpenTerminal };
}

const followUp = () => screen.getByRole("button", { name: "Follow-up task" });
const openTerminal = () => screen.getByRole("button", { name: "Open terminal" });
const entry = (name: string) => screen.getByRole("menuitem", { name });
/** Wait until the listings are read and the buttons can act. */
const ready = () => waitFor(() => expect(openTerminal()).not.toHaveAttribute("aria-disabled"));
const calls = (command: string) => invoked.mock.calls.filter(([name]) => name === command);

describe("the two buttons of a run at rest", () => {
  it("GRU-FR-FITU, GRU-FR-TBXR: they stand before the controls that end a run, and an act in flight disables neither", async () => {
    draw(
      inStream({
        commits: ["a1"],
        pullRequest: {
          number: 7,
          url: "https://github.com/acme/app/pull/7",
          state: "open",
          head: "synthesis-work/stream/editor-work",
          base: "main",
        } as GraduationRun["pullRequest"],
      }),
      { busy: true },
    );
    await ready();
    for (const button of [followUp(), openTerminal()]) {
      expect(button).toBeEnabled();
      expect(button).not.toHaveAttribute("aria-disabled");
    }
    expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual([
      "Open change",
      "Refresh pull request",
      "Send back",
      "Stop assistance",
      "Follow-up task",
      "Open terminal",
      "Revert",
    ]);
  });

  it.each([
    ["a run that does agent work", makeRun("r1", "working"), true],
    ["a surface that offers neither", inStream(), false],
  ])("GRU-FR-MNHF, GRU-FR-TBXR: %s has neither button", (_, run, offered) => {
    draw(run, { offered });
    expect(screen.queryByRole("button", { name: "Follow-up task" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open terminal" })).toBeNull();
  });

  it("GRU-FR-WTWI: Follow-up task asks for one draft of the run while its creation runs", async () => {
    const { onFollowUp } = draw();
    await ready();
    let created = () => {};
    onFollowUp.mockImplementation(() => new Promise<void>((resolve) => (created = resolve)));
    await userEvent.click(followUp());
    await userEvent.click(followUp());
    expect(onFollowUp.mock.calls).toEqual([["r1"]]);
    await act(async () => created());
    await userEvent.click(followUp());
    expect(onFollowUp).toHaveBeenCalledTimes(2);
  });

  it.each(["work-streams-changed", "worktree-context-changed", "graduation-queue-changed"])(
    "GRU-FR-PHJK: the listings are read again on %s",
    async (event) => {
      draw();
      await ready();
      streams = [];
      await fire(event);
      await waitFor(() => expect(followUp()).toHaveAttribute("aria-disabled", "true"));
    },
  );

  it("GRU-FR-ZXHV, GRU-FR-SHQM, GRU-FR-MQKA: a removed stream closes the menu, disables both buttons and says why", async () => {
    const { onFollowUp } = draw();
    await ready();
    await userEvent.click(openTerminal());
    await waitFor(() => expect(entry("Host shell")).toHaveFocus());
    streams = [];
    await fire("work-streams-changed");
    const reason = "The work stream of this run was removed.";
    await waitFor(() => expect(followUp()).toHaveAccessibleDescription(reason));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(openTerminal()).toHaveFocus();
    // A later read that unblocks the button opens no menu by itself.
    streams = [summary({ id: "w1" })];
    await fire("work-streams-changed");
    await ready();
    expect(screen.queryByRole("menu")).toBeNull();
    streams = [];
    await fire("work-streams-changed");
    await waitFor(() => expect(followUp()).toHaveAccessibleDescription(reason));
    for (const button of [followUp(), openTerminal()]) {
      expect(button).toHaveAttribute("aria-disabled", "true");
      expect(button).toHaveAccessibleDescription(reason);
      button.focus();
      expect(button).toHaveFocus();
      await userEvent.click(button);
    }
    expect(screen.getAllByText(reason)).toHaveLength(1);
    expect(onFollowUp).not.toHaveBeenCalled();
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("GRU-FR-SHQM: both are disabled with a reason while the place is read", async () => {
    let answer = (_: WorkStreamSummary[]) => {};
    streams = new Promise((resolve) => (answer = resolve));
    draw();
    expect(followUp()).toHaveAccessibleDescription("Reading where this run worked.");
    expect(openTerminal()).toHaveAttribute("aria-disabled", "true");
    await act(async () => answer([summary({ id: "w1" })]));
    await ready();
  });

  it("GRU-FR-ZXHV: a direct run off the active worktree keeps its terminal and names the reason of the follow-up", async () => {
    streams = [];
    worktrees = [worktree(false)];
    draw(
      makeRun("r1", "blocked", {
        streamId: "",
        streamName: "",
        directTarget: { worktreePath: "/repo/side", worktreeName: "side", branch: "feature" },
      }),
    );
    await ready();
    expect(followUp()).toHaveAccessibleDescription(
      "Follow-up task: The worktree of this run is not the active worktree.",
    );
  });

  it("GRU-FR-TBXR, TRM-FR-DQYZ: Windows has no terminal", async () => {
    vi.spyOn(window.navigator, "platform", "get").mockReturnValue("Win32");
    draw();
    await waitFor(() => expect(followUp()).not.toHaveAttribute("aria-disabled"));
    expect(screen.queryByRole("button", { name: "Open terminal" })).toBeNull();
  });
});

describe("the Open terminal menu", () => {
  it.each([
    ["Host shell", "host_shell", null],
    ["Agent CLI · Codex", "agent_cli", "codex"],
  ])(
    "GRU-FR-DQCQ, GRU-FR-PWJY, GRU-FR-MQKA, TRM-FR-ZFKK: the keyboard opens %s on the run's target",
    async (name, kind, vendor) => {
      const { onOpenTerminal } = draw();
      await ready();
      openTerminal().focus();
      await userEvent.keyboard("{Enter}");
      await waitFor(() => expect(entry("Host shell")).toHaveFocus());
      expect(openTerminal()).toHaveAttribute("aria-expanded", "true");
      await waitFor(() =>
        expect(entry("Agent CLI · Codex")).not.toHaveAttribute("aria-disabled"),
      );
      if (kind === "agent_cli") await userEvent.keyboard("{ArrowDown}");
      expect(entry(name)).toHaveFocus();
      await userEvent.keyboard("{Enter}");
      await waitFor(() => expect(onOpenTerminal).toHaveBeenCalledWith(session));
      expect(terminalsSnapshot().sessions).toContainEqual(session);
      expect(calls("create_terminal")).toEqual([
        ["create_terminal", { target, kind, vendor, startFolder: null }],
      ]);
      expect(screen.queryByRole("menu")).toBeNull();
    },
  );

  it("GRU-FR-MQKA: a failed create stays in the menu, and Escape returns the focus", async () => {
    createRefusal = { code: "target_gone" };
    const { onOpenTerminal } = draw();
    await ready();
    await userEvent.click(openTerminal());
    await userEvent.click(entry("Host shell"));
    expect(await screen.findByRole("alert")).toHaveTextContent("This target is gone.");
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(openTerminal()).toHaveFocus();
    expect(onOpenTerminal).not.toHaveBeenCalled();
    // GRU-FR-VWPP: each open reads the targets.
    await userEvent.click(openTerminal());
    expect(calls("list_terminal_targets")).toHaveLength(2);
  });

  it.each([
    ["the target does not offer the vendor", {}, "Codex is not available for this target."],
    ["a run that records no agent", { workBackend: null }, "This run records no agent."],
  ])("GRU-FR-VWPP: Agent CLI is disabled with its reason: %s", async (_, over, reason) => {
    targets = [{ ...targets[0], kinds: [] }];
    draw(inStream(over));
    await ready();
    await userEvent.click(openTerminal());
    const agent = () => screen.getByRole("menuitem", { name: /^Agent CLI/ });
    await waitFor(() => expect(agent()).toHaveTextContent(reason));
    expect(agent()).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(agent());
    expect(calls("create_terminal")).toEqual([]);
  });
});
