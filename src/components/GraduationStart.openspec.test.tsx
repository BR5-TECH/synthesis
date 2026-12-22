import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import { CHANGE_NAME_RULE } from "../state/openspec/changeName";
import type { OpenSpecStatus, WorkStreamSummary } from "../types";
import { chooseRunningStream } from "../test/graduationStartHarness";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));

import { GraduationStart } from "./GraduationStart";
import { DIRECT_PROPOSE_REASON } from "./GraduationStart/proposeChange";

const stream = (id: string): WorkStreamSummary =>
  ({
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
    },
    queuedRunCount: 0,
    aheadOfBase: 0,
    behindBase: 0,
  }) as WorkStreamSummary;

const ACTIVE: OpenSpecStatus = {
  setting: "auto",
  usesOpenspec: true,
  active: true,
  cli: { state: "available", path: "/usr/local/bin/openspec", version: "1.17.0" },
};

/** What `get_openspec_status` answers, or a code it rejects with. */
let status: OpenSpecStatus | { reject: string };
let refusal: unknown;
let streams: WorkStreamSummary[];

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

beforeEach(() => {
  resetLogBufferForTest();
  status = ACTIVE;
  refusal = null;
  streams = [stream("editor-work")];
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return undefined;
      case "get_openspec_status":
        if ("reject" in status) throw status.reject;
        return status;
      case "list_work_streams":
        return streams;
      case "get_graduation_capacity":
        return { limit: 2, inUse: 0, waitingForSlot: [] };
      case "list_graduation_queue":
        return { projectKey: "/Users/demo/dev/acme", runs: [] };
      case "list_worktrees_and_branches":
        return { worktrees: [{ path: "/r", name: "r", branch: "main", isDetached: false, isActive: true }], branches: [{ name: "main" }] };
      case "get_branch_write_guard":
        return { guarded: false };
      case "preflight_direct_graduation":
        return {
          worktreePath: "/Users/demo/dev/acme",
          worktreeName: "acme",
          branch: "feature",
          isDetached: false,
          dirtyPaths: [],
        };
      case "create_work_stream":
        return { id: "made", name: "made" };
      case "add_factory_adhoc_item":
        return { itemId: "adhoc-1" };
      case "open_settings_window":
        return undefined;
      case "start_graduation":
        if (refusal) throw refusal;
        return { id: "g-1" };
      case "start_direct_graduation":
        return { id: "g-2" };
      default:
        throw new Error(`unexpected command ${cmd}`);
    }
  });
});
afterEach(cleanup);

function draw(draftName = "Add Logout Button", draftId = "3f2a9c11") {
  const onStarted = vi.fn();
  const onClose = vi.fn();
  render(
    <GraduationStart draftId={draftId} draftName={draftName} onClose={onClose} onStarted={onStarted} />,
  );
  return { onStarted, onClose };
}

const confirm = () => screen.getByTestId("graduation-start-confirm");
const graduateAs = () => screen.queryByRole("radiogroup", { name: "Implement as" });
const nameField = () => screen.getByRole("textbox", { name: "OpenSpec change name" });
const segment = (name: string) => screen.getByRole("radio", { name });

/** Choose Running stream, and wait until the dialog has read the status. */
async function settled() {
  await chooseRunningStream();
  await waitFor(() => expect(calls("get_openspec_status")).toHaveLength(1));
  await waitFor(() => expect(confirm()).not.toBeDisabled());
}

describe("what the run makes while OpenSpec mode is active", () => {
  it("GSD-FR-DCLQ / GSD-FR-VKLD, PVC-FR-NEXL: reads the status once on open and asks Implement as, resting on Propose OpenSpec change", async () => {
    draw();
    await settled();
    expect(graduateAs()).toBeInTheDocument();
    expect(screen.getByText("Implement as", { selector: "legend" })).toBeInTheDocument();
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(
      expect.arrayContaining(["Propose OpenSpec change", "Implement directly"]),
    );
    expect(segment("Propose OpenSpec change")).toHaveAttribute("aria-checked", "true");
    expect(segment("Implement directly")).toHaveAttribute("aria-checked", "false");
    expect(calls("get_openspec_status")).toHaveLength(1);
  });

  it("GSD-FR-DCLQ: the Implement as row is a two-segment row, so both labels have half of its width", async () => {
    draw();
    await settled();
    // jsdom cannot measure a cut label. The two-segment class is what gives
    // each segment half of the row (see the stylesheet invariant).
    const row = screen.getByRole("radiogroup", { name: "Implement as" });
    expect(row).toHaveClass("graduation-start__destination-row");
    expect(row).toHaveClass("graduation-start__destination-row--two");
    expect(within(row).getAllByRole("radio")).toHaveLength(2);
    // The destination toggle keeps its four equal tracks.
    expect(screen.getByRole("radiogroup", { name: "Where the run works" })).not.toHaveClass(
      "graduation-start__destination-row--two",
    );
  });

  it("GSD-FR-DCLQ: while the mode is not active the dialog asks nothing of it and starts a draft run", async () => {
    status = { ...ACTIVE, active: false };
    const { onStarted } = draw();
    await settled();
    expect(graduateAs()).toBeNull();
    expect(screen.queryByRole("textbox", { name: "OpenSpec change name" })).toBeNull();
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(calls("start_graduation")[0][1]).toMatchObject({ openspecChange: null });
  });

  it("GSD-FR-DCLQ: a status that cannot be read shows no choice and starts a draft run", async () => {
    status = { reject: "no_open_project" };
    const { onStarted } = draw();
    await settled();
    expect(graduateAs()).toBeNull();
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(calls("start_graduation")[0][1]).toMatchObject({ openspecChange: null });
  });

  it("GSD-FR-CKSV: Propose OpenSpec change shows the OpenSpec change name field, prefilled from the draft name and id", async () => {
    draw("Add Logout Button!", "3F2A9c-77");
    await settled();
    expect(nameField()).toHaveValue("add-logout-button-3f2a");
  });

  it("GSD-FR-DCBH: a name that is not valid disables the confirm and states the rule under the field", async () => {
    draw();
    await settled();
    await userEvent.clear(nameField());
    await userEvent.type(nameField(), "Bad_Name");
    expect(confirm()).toBeDisabled();
    expect(screen.getByTestId("graduation-change-name-error")).toHaveTextContent(CHANGE_NAME_RULE);
    expect(nameField()).toHaveAttribute("aria-invalid", "true");
    await userEvent.clear(nameField());
    await userEvent.type(nameField(), "good-name");
    expect(confirm()).not.toBeDisabled();
    expect(screen.queryByTestId("graduation-change-name-error")).toBeNull();
  });

  it.each([
    ["openspec_change_exists", "already on that stream"],
    ["invalid_change_name", CHANGE_NAME_RULE],
  ])("GSD-FR-DCBH: a refusal %s renders against the field", async (code, words) => {
    refusal = code;
    const { onStarted } = draw();
    await settled();
    await userEvent.click(confirm());
    const error = await screen.findByTestId("graduation-change-name-error");
    expect(error).toHaveTextContent(words);
    expect(screen.queryByTestId("graduation-start-error")).toBeNull();
    expect(onStarted).not.toHaveBeenCalled();
  });

  it("GSD-FR-AGPL: Propose OpenSpec change offers the three stream destinations and disables Work directly with the reason", async () => {
    draw();
    await settled();
    expect(segment("Running stream")).not.toBeDisabled();
    expect(segment("New stream")).not.toBeDisabled();
    expect(segment("Factory work queue")).not.toBeDisabled();
    expect(segment("Work directly")).toBeDisabled();
    expect(screen.getByTestId("graduation-direct-reason")).toHaveTextContent(DIRECT_PROPOSE_REASON);
  });

  it("GSD-FR-AGPL: Implement directly offers all four destinations", async () => {
    draw();
    await settled();
    await userEvent.click(segment("Implement directly"));
    expect(segment("Work directly")).not.toBeDisabled();
    expect(screen.queryByTestId("graduation-direct-reason")).toBeNull();
    expect(screen.queryByRole("textbox", { name: "OpenSpec change name" })).toBeNull();
  });

  it("GSD-FR-AGPL: a choice of Propose OpenSpec change after Work directly moves the run to a stream", async () => {
    draw();
    await settled();
    await userEvent.click(segment("Implement directly"));
    await userEvent.click(segment("Work directly"));
    await userEvent.click(segment("Propose OpenSpec change"));
    expect(segment("New stream")).toHaveAttribute("aria-checked", "true");
  });

  it("GSD-FR-ZAFX: confirming Propose OpenSpec change invokes start_graduation with the change name, and the confirm names it", async () => {
    const { onStarted } = draw();
    await settled();
    expect(confirm().textContent).toBe("Propose OpenSpec change");
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(calls("start_graduation")[0][1]).toEqual({
      draftId: "3f2a9c11",
      streamId: "editor-work",
      standingWork: "commit",
      standingWorkMessage: null,
      openspecChange: "add-logout-button-3f2a",
    });
  });

  it("GSD-FR-ZAFX: Propose OpenSpec change on a new stream creates the stream first, then starts with the change name", async () => {
    const { onStarted } = draw();
    await settled();
    await userEvent.click(segment("New stream"));
    await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "made");
    // The confirm names the propose run, not the destination.
    expect(confirm().textContent).toBe("Propose OpenSpec change");
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    const order = invokeMock.mock.calls.map(([cmd]) => cmd);
    expect(order.indexOf("create_work_stream")).toBeLessThan(order.indexOf("start_graduation"));
    expect(calls("start_graduation")[0][1]).toMatchObject({
      streamId: "made",
      openspecChange: "add-logout-button-3f2a",
    });
  });

  it("GSD-FR-ZAFX / GSD-FR-BZHW: confirming Implement starts what the destination names, with no change name", async () => {
    const { onStarted } = draw();
    await settled();
    await userEvent.click(segment("Implement directly"));
    // The confirm names the destination, Running stream, and not the propose run.
    expect(confirm().textContent).toBe("Implement");
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(calls("start_graduation")[0][1]).toMatchObject({ openspecChange: null });
  });

  it("GSD-FR-ZAFX, GSD-FR-UQZH: Propose OpenSpec change on the Factory work queue adds the item with the change name and starts no run", async () => {
    const { onClose } = draw();
    await settled();
    await userEvent.click(segment("Factory work queue"));
    expect(segment("Factory work queue")).toHaveAttribute("aria-checked", "true");
    // The confirm names what it does, which is adding to the queue.
    expect(confirm().textContent).toBe("Add to the queue");
    await userEvent.click(confirm());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(calls("add_factory_adhoc_item")).toEqual([
      [
        "add_factory_adhoc_item",
        { draftId: "3f2a9c11", name: "Add Logout Button", openspecChange: "add-logout-button-3f2a" },
      ],
    ]);
    expect(calls("start_graduation")).toHaveLength(0);
    expect(calls("create_work_stream")).toHaveLength(0);
  });

  it("GSD-FR-ZAFX / GSD-FR-BZHW: the confirm of Implement names each other destination", async () => {
    draw();
    await settled();
    await userEvent.click(segment("Implement directly"));
    await userEvent.click(segment("New stream"));
    expect(confirm().textContent).toBe("Create stream and implement");
    await userEvent.click(segment("Factory work queue"));
    expect(confirm().textContent).toBe("Add to the queue");
    await userEvent.click(segment("Work directly"));
    await waitFor(() => expect(confirm()).not.toBeDisabled());
    expect(confirm().textContent).toBe("Implement here");
  });

  it("GSD-FR-ZAFX: Implement with Work directly invokes the direct start", async () => {
    const { onStarted } = draw();
    await settled();
    await userEvent.click(segment("Implement directly"));
    await userEvent.click(segment("Work directly"));
    await waitFor(() => expect(confirm()).not.toBeDisabled());
    await userEvent.click(confirm());
    await waitFor(() => expect(onStarted).toHaveBeenCalled());
    expect(calls("start_direct_graduation")).toHaveLength(1);
    expect(calls("start_graduation")).toHaveLength(0);
  });

  it.each<[unknown, string]>([
    [{ code: "cli_unavailable", detail: "not_found", diagnostics: [] }, "The OpenSpec CLI is not installed on this machine."],
    [
      { code: "cli_unavailable", detail: "failed", diagnostics: [] },
      "The OpenSpec CLI on this machine does not start or does not report its version.",
    ],
    [{ code: "openspec_mode_inactive", diagnostics: [] }, "OpenSpec mode is off for this project."],
  ])(
    "GSD-FR-RFIG, OFN-FR-EPIG, OFN-FR-HEVB: a propose start refused with %# renders its notice, its settings route, and that no run started",
    async (reject, sentence) => {
      refusal = reject;
      draw();
      await settled();
      await userEvent.click(confirm());
      const error = await screen.findByTestId("graduation-start-error");
      expect(within(error).getByRole("alert")).toHaveTextContent(`${sentence} No run started.`);
      await userEvent.click(within(error).getByRole("button", { name: "Open OpenSpec settings" }));
      await waitFor(() =>
        expect(invokeMock.mock.calls.find((c) => c[0] === "open_settings_window")?.[1]).toEqual({
          section: "project/openspec",
        }),
      );
      // The dialog stays open, with no other sentence of the same failure.
      expect(screen.getAllByText(sentence, { exact: false })).toHaveLength(1);
    },
  );
});

describe("a status that arrives late", () => {
  it("GSD-FR-AGPL: a status read after Work directly was chosen moves the propose run to a stream", async () => {
    let answer: (value: OpenSpecStatus) => void = () => {};
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation((cmd: string, args?: unknown) =>
      cmd === "get_openspec_status"
        ? new Promise<OpenSpecStatus>((resolve) => {
            answer = resolve;
          })
        : base(cmd, args),
    );
    draw();
    await screen.findByTestId("graduation-destination");
    expect(confirm()).toBeDisabled();
    await userEvent.click(segment("Work directly"));
    answer(ACTIVE);
    await waitFor(() => expect(segment("New stream")).toHaveAttribute("aria-checked", "true"));
    expect(segment("Work directly")).toBeDisabled();
    // GSD-FR-QVYA: the segment that held focus is disabled now.
    await waitFor(() => expect(segment("Propose OpenSpec change")).toHaveFocus());
  });

  it("GSD-FR-QVYA, GSD-FR-RRBM: a move off New stream before the status arrives does not take the first focus", async () => {
    let answer: (value: OpenSpecStatus) => void = () => {};
    const base = invokeMock.getMockImplementation()!;
    invokeMock.mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_openspec_status") {
        return new Promise<OpenSpecStatus>((resolve) => {
          answer = resolve;
        });
      }
      if (cmd === "list_worktrees_and_branches") {
        return {
          worktrees: [{ path: "/r", name: "r", branch: null, isDetached: true, isActive: true }],
          branches: [],
        };
      }
      return base(cmd, args);
    });
    draw();
    await waitFor(() => expect(segment("Running stream")).toBeChecked());
    await act(async () => answer(ACTIVE));
    await waitFor(() => expect(segment("Propose OpenSpec change")).toHaveFocus());
  });

  it.each([
    { mode: "active", first: "list_work_streams", last: "get_openspec_status" },
    { mode: "active", first: "get_openspec_status", last: "list_work_streams" },
    { mode: "not active", first: "list_work_streams", last: "get_openspec_status" },
    { mode: "not active", first: "get_openspec_status", last: "list_work_streams" },
  ])(
    "GSD-FR-WMTD, GSD-FR-DCLQ, GSD-FR-QVYA: with the mode $mode, the first question takes the focus when $last answers last",
    async ({ mode, first, last }) => {
      status = { ...ACTIVE, active: mode === "active" };
      const base = invokeMock.getMockImplementation()!;
      const release: Record<string, () => void> = {};
      invokeMock.mockImplementation((cmd: string, args?: unknown) =>
        cmd === first || cmd === last
          ? new Promise((resolve) => {
              release[cmd] = () => resolve(base(cmd, args));
            })
          : base(cmd, args),
      );
      draw();
      await act(async () => release[first]());
      await act(async () => release[last]());
      await waitFor(() =>
        expect(
          mode === "active"
            ? segment("Propose OpenSpec change")
            : screen.getByRole("textbox", { name: "Name" }),
        ).toHaveFocus(),
      );
    },
  );
});
