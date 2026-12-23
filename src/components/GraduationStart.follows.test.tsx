/**
 * The start dialog of a draft that follows a run
 * (`../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-RAFP to
 * GSD-FR-HRBJ).
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { resetLogBufferForTest } from "../logging";
import { makeQueue, makeRun } from "../test/graduationFixtures";
import { otherCommand } from "../test/invokeMocks";
import { summary } from "../test/streamFixtures";
import type { GraduationQueue, WorkStreamSummary } from "../types";
import { GraduationStart } from "./GraduationStart";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
let listeners: Array<[string, (event: { payload: unknown }) => void]> = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    listeners.push([name, handler]);
    return () => {};
  },
}));

const invoked = vi.mocked(invoke);

const pinned = { worktreePath: "/repo", worktreeName: "acme", branch: "main" };
const inStream = makeRun("r1", "completed", { streamId: "w2", streamName: "second" });
const direct = makeRun("r1", "completed", { streamId: "", streamName: "", directTarget: pinned });

let streams: WorkStreamSummary[];
let queue: Promise<GraduationQueue> | GraduationQueue;
let openspec: boolean;
let detached: boolean;
/** The answer to the streams read, where a test holds it back. */
let streamsAnswer: Promise<WorkStreamSummary[]> | null;

beforeEach(() => {
  listeners = [];
  resetLogBufferForTest();
  streams = [summary({ id: "w1", name: "first" }), summary({ id: "w2", name: "second" })];
  queue = makeQueue([inStream]);
  openspec = false;
  detached = false;
  streamsAnswer = null;
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    switch (command) {
      case "list_work_streams":
        return streamsAnswer ?? streams;
      case "list_graduation_queue":
        return queue;
      case "get_openspec_status":
        return { active: openspec };
      case "get_graduation_capacity":
        return { limit: 4, inUse: 0, waitingForSlot: [] };
      case "list_worktrees_and_branches":
        return {
          repositoryRoot: "/repo",
          activeWorktreePath: "/repo",
          worktrees: [
            {
              path: "/repo",
              name: "acme",
              branch: "main",
              headShortHash: "a91bc04",
              isDetached: detached,
              isActive: true,
              isPrimary: true,
              isMissing: false,
            },
          ],
          branches: [],
        };
      case "preflight_direct_graduation":
        return { ...pinned, isDetached: detached, dirtyPaths: [] };
      case "start_graduation":
        return { id: "g-2" };
      default:
        return otherCommand(command);
    }
  });
});
afterEach(() => cleanup());

function draw(followsRunId: string | null = "r1") {
  render(
    <GraduationStart
      draftId="d-1"
      draftName="follow"
      followsRunId={followsRunId}
      onClose={vi.fn()}
      onStarted={vi.fn()}
    />,
  );
}

const radio = (name: string) => screen.getByRole("radio", { name });
const confirm = () => screen.getByTestId("graduation-start-confirm");
const statement = () => screen.getByTestId("graduation-start-follows");
const picker = () => screen.getByRole("combobox", { name: "Work stream" });
/** The preselection is settled once the words name the followed run. */
const settled = (text: string) => waitFor(() => expect(statement()).toHaveTextContent(text));

describe("a draft that follows a run", () => {
  it("GSD-FR-RAFP, GSD-FR-TKIF, GSD-FR-HRBJ: a stream run preselects its stream and starts there", async () => {
    draw();
    await settled("This change follows the run “Run r1”, which worked in the work stream “second”.");
    expect(radio("Running stream")).toBeChecked();
    expect(picker()).toHaveValue("w2");
    await waitFor(() => expect(picker()).toHaveFocus());
    await userEvent.click(confirm());
    expect(invoked.mock.calls.find(([c]) => c === "start_graduation")?.[1]).toMatchObject({
      streamId: "w2",
    });
  });

  it("GSD-FR-TKIF: a direct run on the active worktree preselects Work directly and Implement directly", async () => {
    queue = makeQueue([direct]);
    openspec = true;
    draw();
    await settled("which worked in the worktree “acme”.");
    expect(radio("Work directly")).toBeChecked();
    expect(radio("Implement directly")).toBeChecked();
  });

  it("GSD-FR-QVYA: a preselected Work directly takes the first focus", async () => {
    queue = makeQueue([direct]);
    draw();
    await settled("which worked in the worktree “acme”.");
    await waitFor(() => expect(radio("Work directly")).toHaveFocus());
  });

  it("GSD-FR-TKIF: a direct run stays preselected where the streams are read last", async () => {
    queue = makeQueue([direct]);
    let answer = (_: WorkStreamSummary[]) => {};
    streamsAnswer = new Promise((resolve) => (answer = resolve));
    draw();
    // Every other read answers before the streams do.
    await act(async () => {});
    await act(async () => answer(streams));
    await settled("which worked in the worktree “acme”.");
    expect(radio("Work directly")).toBeChecked();
  });

  it.each(["queue", "streams"])(
    "GSD-FR-TKIF, GSD-FR-RRBM: a direct run stays preselected on a detached worktree where the %s is read last",
    async (last) => {
      detached = true;
      const runs = makeQueue([direct]);
      queue = runs;
      let answer = () => {};
      if (last === "queue") queue = new Promise((resolve) => (answer = () => resolve(runs)));
      else streamsAnswer = new Promise((resolve) => (answer = () => resolve(streams)));
      draw();
      await act(async () => {});
      await act(async () => answer());
      await settled("which worked in the worktree “acme”.");
      expect(radio("Work directly")).toBeChecked();
      expect(confirm()).toBeDisabled();
    },
  );

  it.each([
    ["the stream was removed", () => (streams = [streams[0]]), "That stream was removed."],
    [
      "the worktree is not active",
      () =>
        (queue = makeQueue([
          { ...direct, directTarget: { ...pinned, worktreePath: "/repo/side", worktreeName: "side" } },
        ])),
      "That worktree is not the active worktree.",
    ],
    ["the run is not in the queue", () => (queue = makeQueue([])), "The followed run could not be read."],
    [
      "the queue cannot be read",
      () =>
        invoked.mockImplementation(
          (
            (base) => async (command: string) => {
              if (command === "list_graduation_queue") throw "store_unreadable";
              return base(command as never);
            }
          )(invoked.getMockImplementation()!),
        ),
      "The followed run could not be read.",
    ],
  ])("GSD-FR-ERPB: the dialog rests as usual and says why: %s", async (_, arrange, words) => {
    arrange();
    draw();
    await settled(words);
    expect(radio("New stream")).toBeChecked();
    await waitFor(() => expect(confirm()).toBeEnabled());
  });

  it.each([
    [
      "a destination",
      inStream,
      () => userEvent.click(radio("Factory work queue")),
      () => expect(radio("Factory work queue")).toBeChecked(),
    ],
    [
      "a stream",
      inStream,
      async () => {
        await userEvent.click(radio("Running stream"));
        await userEvent.selectOptions(picker(), "w1");
      },
      () => expect(picker()).toHaveValue("w1"),
    ],
    [
      // GSD-FR-AGPL: Work directly makes no proposal, so the dialog rests.
      "Propose on a direct run",
      direct,
      async () => {
        await userEvent.click(radio("Implement directly"));
        await userEvent.click(radio("Propose OpenSpec change"));
      },
      () => {
        expect(radio("Propose OpenSpec change")).toBeChecked();
        expect(radio("New stream")).toBeChecked();
      },
    ],
  ])(
    "GSD-FR-HRBJ: the confirm waits, and %s the author chose meanwhile stands",
    async (_, run, choose, stands) => {
      openspec = true;
      let answer = (_: GraduationQueue) => {};
      queue = new Promise((resolve) => (answer = resolve));
      draw();
      await screen.findByTestId("graduation-destination");
      expect(confirm()).toBeDisabled();
      await choose();
      await act(async () => answer(makeQueue([run])));
      await settled("which worked in");
      stands();
      expect(confirm()).toBeEnabled();
    },
  );

  it("GSD-FR-RAFP: the preselection applies one time, and the author can then change it", async () => {
    draw();
    await settled("the work stream “second”");
    await userEvent.click(radio("Factory work queue"));
    await act(async () => {
      for (const [name, handler] of listeners) {
        if (name === "graduation-queue-changed") handler({ payload: {} });
      }
    });
    expect(radio("Factory work queue")).toBeChecked();
  });

  it("GSD-FR-RAFP: a draft that follows no run says nothing about one", async () => {
    draw(null);
    await screen.findByTestId("graduation-destination");
    expect(screen.queryByTestId("graduation-start-follows")).toBeNull();
    expect(radio("New stream")).toBeChecked();
  });
});
