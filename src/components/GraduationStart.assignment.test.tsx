/**
 * The assignment targets of the start dialog
 * (`../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-GYOY,
 * GSD-FR-REPH, GSD-FR-UQZH, GSD-FR-KLQD, GSD-FR-WJHN, GSD-FR-RRBM,
 * GSD-FR-YSMC).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { chooseRunningStream } from "../test/graduationStartHarness";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

import { GraduationStart } from "./GraduationStart";
import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import { mainGuard, scriptedReads } from "../test/mainBranchWriteFixtures";
import { resetToasts, visibleToasts } from "../state/toasts";
import type { WorkStreamSummary } from "../types";

const stream = (id: string, over: Record<string, unknown> = {}): WorkStreamSummary => ({
  stream: {
    id,
    name: id,
    projectKey: "/p",
    branch: `synthesis-work/stream/${id}`,
    baseBranch: "release/2.1",
    baseRevision: "a91bc04",
    worktreePath: `/tmp/${id}`,
    createdAt: "2026-09-06T09:00:00Z",
    isMissing: false,
    ...over,
  },
  queuedRunCount: 0,
  aheadOfBase: 0,
  behindBase: 0,
  baseTipRevision: "a91bc04",
  missingCommits: [],
  branchMissing: false,
});

let streams: WorkStreamSummary[];
let startRefusal: string | null;
let adhocRefusal: string | null;

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  streams = [stream("editor-work"), stream("registry-work", { busyRunId: "g-9" })];
  startRefusal = null;
  adhocRefusal = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (command: string) => {
    switch (command) {
      case "list_work_streams":
        return streams;
      case "get_graduation_capacity":
        return { limit: 4, inUse: 0, waitingForSlot: [] };
      case "list_graduation_queue":
        return { projectKey: "/p", runs: [] };
      case "list_worktrees_and_branches":
        return {
          worktrees: [{ path: "/r", name: "r", branch: "main", isDetached: false, isActive: true }],
          branches: [],
        };
      case "create_work_stream":
        return { id: "made" };
      case "start_graduation":
        if (startRefusal) throw startRefusal;
        return { id: "g-1" };
      case "add_factory_adhoc_item":
        if (adhocRefusal) throw adhocRefusal;
        return { itemId: "adhoc-1" };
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
  const onClose = vi.fn();
  const onStarted = vi.fn();
  render(
    <GraduationStart draftId="d-1" draftName="Run logs" onClose={onClose} onStarted={onStarted} />,
  );
  return { onClose, onStarted };
}

const radio = (name: string) => screen.getByRole("radio", { name });
const confirm = () => screen.getByTestId("graduation-start-confirm");
const calls = (command: string) => invokeMock.mock.calls.filter((c) => c[0] === command);

describe("the running stream (GSD-FR-GYOY, GSD-FR-REPH)", () => {
  it("GSD-FR-GYOY: it preselects the stream that a run holds now", async () => {
    draw();
    await chooseRunningStream();
    const picker = screen.getByRole("combobox", { name: "Work stream" });
    expect(picker).toHaveValue("registry-work");
  });

  it("GSD-FR-GYOY: with no run holding a stream it preselects the first live stream", async () => {
    streams = [stream("editor-work"), stream("registry-work")];
    draw();
    await chooseRunningStream();
    const picker = screen.getByRole("combobox", { name: "Work stream" });
    expect(picker).toHaveValue("editor-work");
  });

  it("GSD-FR-REPH: it states the branch the pull request will target, from the selected stream", async () => {
    draw();
    await chooseRunningStream();
    const target = await screen.findByTestId("graduation-start-target");
    expect(target).toHaveTextContent("The pull request will target release/2.1.");
  });
});

describe("the factory work queue (GSD-FR-UQZH, GSD-FR-KLQD, GSD-FR-WJHN)", () => {
  it("GSD-FR-UQZH, GSD-FR-KLQD, GSD-FR-WJHN: it asks a name alone, adds the item under the draft's name, starts no run and closes", async () => {
    const { onClose, onStarted } = draw();
    await screen.findByTestId("graduation-destination");
    await userEvent.click(radio("Factory work queue"));
    expect(screen.getByTestId("graduation-factory-note")).toHaveTextContent(
      "This choice approves the item for the factory. It shows in the work queue.",
    );
    // No stream, no standing-work choice and no commit message.
    expect(screen.queryByRole("combobox", { name: "Work stream" })).toBeNull();
    expect(screen.queryByTestId("standing-work-choice")).toBeNull();
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveAttribute("placeholder", "Run logs");
    expect(confirm()).toBeEnabled();
    expect(confirm().textContent).toBe("Add to the queue");

    await userEvent.click(confirm());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(calls("add_factory_adhoc_item")).toEqual([
      ["add_factory_adhoc_item", { draftId: "d-1", name: "Run logs", openspecChange: null }],
    ]);
    expect(calls("start_graduation")).toHaveLength(0);
    expect(calls("create_work_stream")).toHaveLength(0);
    expect(onStarted).not.toHaveBeenCalled();
    expect(visibleToasts().map((t) => t.title)).toContain("Added to the factory work queue.");
  });

  it("GSD-FR-UQZH: a name the author types takes the place of the draft's name", async () => {
    const { onClose } = draw();
    await screen.findByTestId("graduation-destination");
    await userEvent.click(radio("Factory work queue"));
    await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "Logs for the factory");
    await userEvent.click(confirm());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(calls("add_factory_adhoc_item")[0][1]).toMatchObject({ name: "Logs for the factory" });
  });

  it("GSD-FR-JYRP: a refusal renders in the dialog, which stays open", async () => {
    adhocRefusal = "docker_backend_unverified";
    const { onClose } = draw();
    await screen.findByTestId("graduation-destination");
    await userEvent.click(radio("Factory work queue"));
    await userEvent.click(confirm());
    const alert = await screen.findByTestId("graduation-start-error");
    expect(alert).toHaveAttribute("role", "alert");
    expect(onClose).not.toHaveBeenCalled();
    expect(visibleToasts()).toHaveLength(0);
  });
});

describe("a run on a new stream (GSD-FR-RRBM)", () => {
  it("GSD-FR-RRBM: a start refused with target_branch_required renders inline", async () => {
    startRefusal = "target_branch_required";
    const { onStarted } = draw();
    await screen.findByTestId("graduation-destination");
    await userEvent.click(radio("New stream"));
    await screen.findByTestId("graduation-new-stream-branch");
    await userEvent.click(confirm());
    const alert = await screen.findByTestId("graduation-start-error");
    expect(alert).toHaveTextContent("not on a branch");
    expect(alert).toHaveTextContent("No run was created.");
    expect(onStarted).not.toHaveBeenCalled();
  });
});

describe("the main branch write check (GSD-FR-YSMC)", () => {
  it("GSD-FR-YSMC: a stream start reads no branch write guard and asks no confirmation", async () => {
    const reads = scriptedReads(mainGuard());
    const { onStarted } = draw();
    await chooseRunningStream();
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(reads.reads).toEqual([]);
    expect(screen.queryByTestId("main-branch-write-section")).toBeNull();
  });

  it("GSD-FR-YSMC: a direct start reads the guard of the active branch", async () => {
    const reads = scriptedReads(mainGuard());
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "preflight_direct_graduation") {
        return {
          worktreePath: "/r",
          worktreeName: "r",
          branch: "main",
          isDetached: false,
          dirtyPaths: [],
        };
      }
      if (command === "list_work_streams") return streams;
      if (command === "list_worktrees_and_branches") {
        return {
          worktrees: [{ path: "/r", name: "r", branch: "main", isDetached: false, isActive: true }],
          branches: [],
        };
      }
      if (command === "get_graduation_capacity") return { limit: 4, inUse: 0, waitingForSlot: [] };
      if (command === "list_graduation_queue") return { projectKey: "/p", runs: [] };
      return otherCommand(command);
    });
    draw();
    await screen.findByTestId("graduation-destination");
    await userEvent.click(radio("Work directly"));
    await screen.findByTestId("main-branch-write-section");
    expect(reads.reads[0]).toEqual({ branch: null, refresh: false });
  });
});
