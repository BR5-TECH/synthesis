/**
 * The project-wide limit of graduation runs in the start dialog
 * (`../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-LHQY,
 * GSD-FR-KDBU, GSD-FR-NOID).
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import type { ExecutorPoolState, GraduationCapacity, WorkStreamSummary } from "../types";
import { computeKinds, executorPoolState, executorView } from "../test/computeFixtures";
import { GraduationStart } from "./GraduationStart";
import { otherCommand } from "../test/invokeMocks";
import { resetLogBufferForTest } from "../logging";
import { chooseRunningStream } from "../test/graduationStartHarness";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));

type EventHandler = (event: { payload: unknown }) => void;
let handlers: Array<[string, EventHandler]> = [];
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: EventHandler) => {
    handlers.push([name, handler]);
    return Promise.resolve(() => {
      handlers = handlers.filter(([, h]) => h !== handler);
    });
  },
}));
const fireQueueChanged = () =>
  act(() => {
    handlers
      .filter(([name]) => name === "graduation-queue-changed")
      .forEach(([, h]) => h({ payload: {} }));
  });

const invoked = vi.mocked(invoke);

const stream = (
  id: string,
  over: Partial<WorkStreamSummary["stream"]> = {},
): WorkStreamSummary => ({
  stream: {
    id,
    name: id,
    projectKey: "/Users/demo/dev/acme",
    branch: `synthesis-work/stream/${id}`,
    baseBranch: "main",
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

const capacityOf = (
  limit: GraduationCapacity["limit"],
  inUse: number,
): GraduationCapacity => ({ limit, inUse, waitingForSlot: [] });

let streams: WorkStreamSummary[];
let capacity: GraduationCapacity | string | undefined;
let pool: ExecutorPoolState;

beforeEach(() => {
  resetLogBufferForTest();
  streams = [stream("editor-work")];
  capacity = capacityOf(2, 0);
  pool = executorPoolState([executorView()]);
  handlers = [];
  invoked.mockReset();
  invoked.mockImplementation(async (command: string) => {
    if (command === "list_work_streams") return streams;
    if (command === "get_graduation_capacity") {
      if (typeof capacity === "string") throw capacity;
      return capacity;
    }
    if (command === "list_worktrees_and_branches") {
      return { worktrees: [{ path: "/r", name: "r", branch: "main", isDetached: false, isActive: true }], branches: [{ name: "main" }] };
    }
    if (command === "load_executor_pool") return pool;
    if (command === "save_executor_pool") return (pool = executorPoolState([executorView()]));
    if (command === "list_compute_providers") return [];
    if (command === "list_compute_kinds") return computeKinds();
    if (command === "create_work_stream") return { id: "made" };
    if (command === "start_graduation") return { id: "g-1" };
    return otherCommand(command);
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

function draw() {
  const onStarted = vi.fn();
  render(
    <GraduationStart
      draftId="d-1"
      draftName="artifact-window"
      onClose={vi.fn()}
      onStarted={onStarted}
    />,
  );
  return { onStarted };
}

const picker = () => screen.getByRole("combobox", { name: "Work stream" });
const graduate = () => screen.getByTestId("graduation-start-confirm");
const choice = () => screen.queryByTestId("standing-work-choice");
const slotNote = () => screen.queryByTestId("graduation-start-slot-wait");
const position = (value: string) =>
  screen.getByTestId("standing-work-choice").querySelector<HTMLInputElement>(
    `input[type="radio"][value="${value}"]`,
  ) as HTMLInputElement;
const capacityReads = () =>
  invoked.mock.calls.filter(([command]) => command === "get_graduation_capacity").length;

/** Choose Running stream, and wait until the dialog has read the capacity. */
async function settled() {
  await chooseRunningStream();
  await waitFor(() => expect(capacityReads()).toBeGreaterThan(0));
  // One more turn, so the answer of the capacity read is rendered.
  await act(async () => {});
}

describe("a project slot that is free", () => {
  it("GSD-FR-WQPD, GSD-FR-LHQY: a free stream with a free slot asks nothing and states no wait", async () => {
    capacity = capacityOf(2, 1);
    const { onStarted } = draw();
    await settled();
    expect(choice()).toBeNull();
    expect(slotNote()).toBeNull();
    expect(screen.queryByTestId("graduation-start-capacity-unread")).toBeNull();
    await userEvent.click(graduate());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(invoked).toHaveBeenCalledWith("start_graduation", {
      draftId: "d-1",
      streamId: "editor-work",
      standingWork: "commit",
      standingWorkMessage: null,
      openspecChange: null,
    });
  });
});

describe("the executor of a run", () => {
  const price = { hourly: 0.012, currency: "EUR" };
  const cloud = executorView({ providerId: "cp-hz", label: "Cloud", kind: "vm_provider", price });

  it("GSD-FR-KWLM: names the first one with room and its price, where the pool holds a provider", async () => {
    pool = executorPoolState([executorView({ state: "full" }), cloud]);
    draw();
    const note = await screen.findByTestId("graduation-start-executor");
    expect(note).toHaveTextContent("The run goes to Cloud now, at EUR 0.0120/h for its VM.");
    // A running stream can have an executor of its own.
    await settled();
    expect(screen.queryByTestId("graduation-start-executor")).toBeNull();
  });

  it.each<[string, () => ExecutorPoolState, GraduationCapacity]>([
    ["the pool holds this machine alone", () => executorPoolState([executorView()]), capacityOf(2, 0)],
    ["the run waits for a project slot", () => executorPoolState([cloud]), capacityOf(2, 2)],
  ])("GSD-FR-KWLM: names no executor where %s", async (_, held, now) => {
    pool = held();
    capacity = now;
    draw();
    await screen.findByRole("textbox", { name: "Name" });
    await waitFor(() => {
      const read = invoked.mock.calls.map(([command]) => command);
      expect(read).toEqual(expect.arrayContaining(["load_executor_pool", "get_graduation_capacity"]));
    });
    await act(async () => {});
    expect(screen.queryByTestId("graduation-start-executor")).toBeNull();
  });

  it("GSD-FR-EXFL, RXU-FR-ACQN: where none is free, the dialog adds a machine and keeps its answers", async () => {
    capacity = { ...capacityOf(4, 1), executorsFull: true };
    pool = executorPoolState([executorView({ state: "full" })]);
    draw();
    const name = await screen.findByRole("textbox", { name: "Name" });
    await userEvent.type(name, "Mine");
    await userEvent.click(screen.getByRole("button", { name: "Add a machine…" }));
    const flow = within(screen.getByRole("dialog", { name: "Add a machine" }));
    expect(await flow.findByRole("button", { name: "Choose Hetzner" })).toBeVisible();
    // Escape closes the flow alone.
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "Add a machine…" })).toHaveFocus();

    await userEvent.click(screen.getByRole("button", { name: "Add a machine…" }));
    capacity = capacityOf(4, 1);
    await userEvent.click(await screen.findByRole("button", { name: "Add Cloud" }));
    await waitFor(() => expect(screen.queryByTestId("graduation-start-executor-wait")).toBeNull());
    expect(screen.queryByRole("dialog", { name: "Add a machine" })).toBeNull();
    expect(name).toHaveValue("Mine");
  });
});

describe("a pool with no free executor", () => {
  const executorNote = () => screen.queryByTestId("graduation-start-executor-wait");

  it("GSD-FR-EXFL, GSD-FR-WQPD: a run onto a free stream says that it waits for an executor and asks the standing work", async () => {
    capacity = { ...capacityOf(4, 1), executorsFull: true };
    draw();
    await settled();
    expect(executorNote()).toHaveTextContent("The run waits for a free executor.");
    expect(slotNote()).toBeNull();
    expect(choice()).not.toBeNull();
  });

  it("GSD-FR-EXFL: a full limit is the one reason that is stated", async () => {
    capacity = { ...capacityOf(2, 2), executorsFull: true };
    draw();
    await settled();
    expect(slotNote()).not.toBeNull();
    expect(executorNote()).toBeNull();
  });
});

describe("a project limit that is full", () => {
  beforeEach(() => {
    capacity = capacityOf(2, 2);
  });

  it("GSD-FR-LHQY, GSD-FR-WQPD: a free stream asks the choice and states the wait for a project slot", async () => {
    const { onStarted } = draw();
    await settled();
    await waitFor(() => expect(slotNote()).toBeInTheDocument());
    expect(slotNote()).toHaveTextContent(
      /.editor-work. is free, but the project already works its limit of 2 implementation runs\. This one waits for a project slot\./,
    );
    // The stream itself is free, so no busy note stands.
    expect(screen.queryByTestId("graduation-start-busy")).toBeNull();
    expect(choice()).toBeInTheDocument();

    await userEvent.click(position("keep"));
    await userEvent.click(graduate());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(invoked).toHaveBeenCalledWith("start_graduation", {
      draftId: "d-1",
      streamId: "editor-work",
      standingWork: "keep",
      standingWorkMessage: null,
      openspecChange: null,
    });
  });

  it("GSD-FR-LHQY, GSD-FR-MZTB: the message the author typed travels with a choice that commits", async () => {
    draw();
    await settled();
    await waitFor(() => expect(choice()).toBeInTheDocument());
    await userEvent.click(position("commit"));
    await userEvent.type(
      screen.getByRole("textbox", { name: /Commit message/ }),
      "  Wait for the slot  ",
    );
    await userEvent.click(graduate());
    await waitFor(() =>
      expect(invoked).toHaveBeenCalledWith("start_graduation", {
        draftId: "d-1",
        streamId: "editor-work",
        standingWork: "commit",
        standingWorkMessage: "Wait for the slot",
        openspecChange: null,
      }),
    );
  });

  it("GSD-FR-KDBU: an occupied stream states both reasons", async () => {
    streams = [stream("editor-work", { busyRunId: "g-9" })];
    draw();
    await settled();
    await waitFor(() => expect(slotNote()).toBeInTheDocument());
    expect(screen.getByTestId("graduation-start-busy")).toHaveTextContent(
      /A run holds .editor-work. now/,
    );
    expect(slotNote()).toHaveTextContent(/limit of 2 implementation runs/);
    expect(slotNote()).toHaveTextContent(/waits for a project slot too/);
    expect(choice()).toBeInTheDocument();
  });

  it("GSD-FR-VKLD: Work directly asks no choice, whatever the limit is", async () => {
    draw();
    await settled();
    await userEvent.click(screen.getByRole("radio", { name: "Work directly" }));
    expect(choice()).toBeNull();
    expect(slotNote()).toBeNull();
  });
});

describe("a limit of Unlimited", () => {
  it("GSD-FR-KDBU: it never makes a run wait for a slot", async () => {
    capacity = capacityOf("unlimited", 40);
    draw();
    await settled();
    expect(slotNote()).toBeNull();
    expect(choice()).toBeNull();
  });
});

describe("a capacity that is not read", () => {
  it("GSD-FR-NOID: a refused read is stated with the refusal, and a free stream is not asked", async () => {
    capacity = "no_project_open";
    draw();
    await settled();
    const unread = await screen.findByTestId("graduation-start-capacity-unread");
    expect(unread).toHaveTextContent(/could not be read/);
    expect(unread).toHaveTextContent(/No project is open\./);
    expect(slotNote()).toBeNull();
    expect(choice()).toBeNull();
  });

  it("GSD-FR-NOID: a read that returns nothing is stated as unread and does not crash", async () => {
    capacity = undefined;
    draw();
    await settled();
    expect(
      await screen.findByTestId("graduation-start-capacity-unread"),
    ).toBeInTheDocument();
    expect(choice()).toBeNull();
  });

  it("GSD-FR-NOID, GSD-FR-WQPD: an occupied stream is still asked, for its own reason alone", async () => {
    capacity = "no_project_open";
    streams = [stream("editor-work", { busyRunId: "g-9" })];
    draw();
    await settled();
    await screen.findByTestId("graduation-start-capacity-unread");
    expect(choice()).toBeInTheDocument();
    expect(slotNote()).toBeNull();
  });
});

describe("a new stream", () => {
  const chooseNew = async () => {
    await userEvent.click(screen.getByRole("radio", { name: "New stream" }));
    await screen.findByTestId("graduation-new-stream-branch");
    await userEvent.type(await screen.findByRole("textbox", { name: "Name" }), "fresh");
  };

  it("GSD-FR-QGTC: it asks no choice while the limit is free", async () => {
    capacity = capacityOf(2, 1);
    const { onStarted } = draw();
    await settled();
    await chooseNew();
    expect(choice()).toBeNull();
    expect(slotNote()).toBeNull();
    await userEvent.click(graduate());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(invoked).toHaveBeenCalledWith("start_graduation", {
      draftId: "d-1",
      streamId: "made",
      standingWork: "commit",
      standingWorkMessage: null,
      openspecChange: null,
    });
  });

  it("GSD-FR-QGTC, GSD-FR-LHQY: a full limit is stated, but no choice is asked and the run carries the resting position", async () => {
    capacity = capacityOf(1, 1);
    const { onStarted } = draw();
    await settled();
    // An answer given for a running stream is not sent for the new stream.
    await userEvent.click(position("commit_and_push"));
    await userEvent.type(screen.getByRole("textbox", { name: /Commit message/ }), "Land it");
    await chooseNew();
    await waitFor(() => expect(slotNote()).toBeInTheDocument());
    expect(slotNote()).toHaveTextContent(
      /The new stream is free, but the project already works its limit of 1 implementation run\. This run waits for a project slot\./,
    );
    expect(choice()).toBeNull();
    expect(screen.queryByRole("textbox", { name: /Commit message/ })).toBeNull();
    await userEvent.click(graduate());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(invoked).toHaveBeenCalledWith("start_graduation", {
      draftId: "d-1",
      streamId: "made",
      standingWork: "commit",
      standingWorkMessage: null,
      openspecChange: null,
    });
  });

  it("GSD-FR-TZGT: a retry on the created stream asks no choice while only the limit is full, and asks it for another stream", async () => {
    capacity = capacityOf(1, 1);
    const base = invoked.getMockImplementation()!;
    let refuse = true;
    invoked.mockImplementation(async (command, args, options) => {
      if (command === "create_work_stream") {
        streams = [...streams, stream("made")];
        return { id: "made" };
      }
      if (command === "start_graduation" && refuse) throw "docker_backend_unverified";
      return base(command, args, options);
    });
    const { onStarted } = draw();
    await settled();
    await chooseNew();
    await userEvent.click(graduate());
    await screen.findByTestId("graduation-start-error");
    await waitFor(() => expect(picker()).toHaveValue("made"));
    expect(slotNote()).toBeInTheDocument();
    expect(choice()).toBeNull();
    await userEvent.selectOptions(picker(), "editor-work");
    expect(choice()).toBeInTheDocument();
    await userEvent.selectOptions(picker(), "made");
    refuse = false;
    await userEvent.click(graduate());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    const starts = invoked.mock.calls.filter(([command]) => command === "start_graduation");
    expect(starts).toHaveLength(2);
    expect(starts[1][1]).toMatchObject({
      streamId: "made",
      standingWork: "commit",
      standingWorkMessage: null,
    });
  });
});

describe("a capacity that moves while the dialog is open", () => {
  it("GSD-FR-LHQY: it is read again on every queue change", async () => {
    capacity = capacityOf(2, 1);
    draw();
    await settled();
    expect(slotNote()).toBeNull();
    expect(choice()).toBeNull();
    const before = capacityReads();

    capacity = capacityOf(2, 2);
    await fireQueueChanged();
    await waitFor(() => expect(slotNote()).toBeInTheDocument());
    expect(capacityReads()).toBe(before + 1);
    expect(choice()).toBeInTheDocument();

    capacity = capacityOf(2, 0);
    await fireQueueChanged();
    await waitFor(() => expect(slotNote()).toBeNull());
    expect(choice()).toBeNull();
  });

  it("GSD-FR-LHQY: the dialog stops listening when it closes", async () => {
    draw();
    await settled();
    expect(handlers.some(([name]) => name === "graduation-queue-changed")).toBe(true);
    cleanup();
    expect(handlers.some(([name]) => name === "graduation-queue-changed")).toBe(false);
  });
});
