/**
 * The start dialog when the branches a new stream may be created from could
 * not be read (`../../specifications/ui/GSD-graduation-start-dialog.md`
 * GSD-FR-YCOM, GSD-FR-QGTC).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

import { GraduationStart } from "./GraduationStart";
import { flushLogs, resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import { BRANCHES_FAILED_ID } from "./GraduationStart/newStream";

/** Whether `list_worktrees_and_branches` fails. */
let branchesFail: boolean;

const LISTING = {
  repositoryRoot: "/r",
  activeWorktreePath: "/r",
  worktrees: [
    {
      path: "/r",
      name: "r",
      branch: "main",
      headShortHash: "a91bc04",
      isDetached: false,
      isActive: true,
      isPrimary: true,
      isMissing: false,
    },
  ],
  branches: [],
};

/** One live stream, as `list_work_streams` answers it. */
const LIVE_STREAM = {
  stream: { id: "w1", name: "editor work", branch: "synthesis-work/stream/w1", baseBranch: "main", isMissing: false },
  queuedRunCount: 0,
};

beforeEach(() => {
  resetLogBufferForTest();
  branchesFail = false;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (command: string) => {
    switch (command) {
      case "list_work_streams":
        return [];
      case "list_worktrees_and_branches":
        if (branchesFail) throw new Error("git_unavailable");
        return LISTING;
      case "get_graduation_capacity":
        return { limit: 2, inUse: 0, waitingForSlot: [] };
      default:
        return otherCommand(command);
    }
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

function draw() {
  render(<GraduationStart draftId="d-1" draftName="Run logs" onClose={vi.fn()} onStarted={vi.fn()} />);
}

const confirm = () => screen.getByTestId("graduation-start-confirm");

async function choose(name: "New stream") {
  await screen.findByTestId("graduation-destination");
  await userEvent.click(screen.getByRole("radio", { name }));
}

describe("the branch of New stream (GSD-FR-YCOM, GSD-FR-JCLL, GSD-FR-RRBM)", () => {
  it("GSD-FR-YCOM: New stream states the failure under the branch line, and its confirm is unavailable with that reason", async () => {
    branchesFail = true;
    draw();
    await choose("New stream");

    const line = await screen.findByTestId("graduation-new-stream-branches-failed");
    expect(line).toHaveTextContent("The branches could not be read.");
    expect(confirm()).toBeDisabled();
    expect(confirm().getAttribute("aria-describedby") ?? "").toContain(line.id);
    // No branch is known, so the dialog names no start point.
    expect(screen.queryByTestId("graduation-new-stream-branch")).not.toBeInTheDocument();
  });

  it("GSD-FR-YCOM: the failure is logged", async () => {
    branchesFail = true;
    draw();
    await choose("New stream");
    await screen.findByTestId("graduation-new-stream-branches-failed");
    flushLogs();
    const records = invokeMock.mock.calls
      .filter((c) => c[0] === "append_log_records")
      .flatMap((c) => (c[1] as { records: Array<{ message: string; level: string }> }).records)
      .filter((r) => r.message === "the active branch could not be read for a graduation");
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
  });

  it("GSD-FR-JCLL, GSD-FR-OCXC, GSD-FR-WJHN: with the branch read, the dialog names it as the start and the target, says the run is queued, and the confirm is available with an empty name", async () => {
    draw();
    await choose("New stream");

    const branch = await screen.findByTestId("graduation-new-stream-branch");
    expect(branch).toHaveTextContent("The run starts from main. The pull request will target main.");
    expect(screen.getByTestId("graduation-new-stream-queued")).toHaveTextContent(
      "The run is queued and starts in queue order when a project slot is free.",
    );
    // The branch is read only: it is a line and no control.
    expect(screen.queryByRole("combobox", { name: "Created from" })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveAttribute("placeholder", "Run logs");
    await waitFor(() => expect(confirm()).toBeEnabled());
    expect(confirm().getAttribute("aria-describedby") ?? "").not.toContain(BRANCHES_FAILED_ID);
  });

  it.each([
    ["Running stream", [LIVE_STREAM], () => screen.getByRole("combobox", { name: "Work stream" })],
    ["Factory work queue", [], () => screen.getByRole("textbox", { name: "Name" })],
  ] as const)(
    "GSD-FR-RRBM, GSD-FR-QVYA: a detached active worktree disables New stream, says why, and moves the choice and the focus to %s",
    async (next, streams, field) => {
      let answer: (listing: unknown) => void = () => {};
      invokeMock.mockImplementation(async (command: string) => {
        switch (command) {
          case "list_work_streams":
            return streams;
          case "list_worktrees_and_branches":
            return new Promise((resolve) => {
              answer = resolve;
            });
          case "get_graduation_capacity":
            return { limit: 2, inUse: 0, waitingForSlot: [] };
          default:
            return otherCommand(command);
        }
      });
      draw();
      // The dialog rests on New stream until the worktrees are read.
      await waitFor(() => expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus());
      answer({
        ...LISTING,
        worktrees: [{ ...LISTING.worktrees[0], branch: null, isDetached: true }],
      });
      const reason = await screen.findByTestId("graduation-new-reason");
      expect(reason).toHaveTextContent("The active worktree is not on a branch");
      expect(screen.getByRole("radio", { name: "New stream" })).toBeDisabled();
      await waitFor(() => expect(screen.getByRole("radio", { name: next })).toBeChecked());
      await waitFor(() => expect(field()).toHaveFocus());
    },
  );

  it("GSD-FR-CXVA, GSD-FR-RRBM: the move off New stream keeps the refusal of the stream listing", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "list_work_streams") throw "no_project_open";
      if (command === "list_worktrees_and_branches") {
        return { ...LISTING, worktrees: [{ ...LISTING.worktrees[0], branch: null, isDetached: true }] };
      }
      return otherCommand(command);
    });
    draw();
    await waitFor(() => expect(screen.getByRole("radio", { name: "Factory work queue" })).toBeChecked());
    expect(screen.getByTestId("graduation-start-error")).toBeInTheDocument();
  });
});
