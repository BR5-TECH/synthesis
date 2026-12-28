import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";

import { resetLogBufferForTest } from "../logging";
import {
  QUIET,
  createBus,
  createInvoke,
  withMigration,
  withOldCopies,
  withSync,
} from "../test/synthesisStatusHarness";
import type { SynthesisStatus } from "../types";

const bus = createBus();
let backend = createInvoke(QUIET);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => backend.mock(cmd, args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, handler: (e: { payload: unknown }) => void) =>
    bus.listen(name, handler),
  emit: () => Promise.resolve(),
}));

import { SynthesisStatusControl } from "./SynthesisStatusControl";

beforeEach(() => {
  resetLogBufferForTest();
  bus.reset();
});
afterEach(cleanup);

async function renderWith(status: SynthesisStatus) {
  backend = createInvoke(status);
  render(<SynthesisStatusControl />);
  // The read answers after the first render, so wait for the read to be asked.
  await vi.waitFor(() => expect(backend.calls("get_synthesis_status")).toBe(1));
}

describe("SynthesisStatusControl text (SSC-FR-NBVE)", () => {
  it("SSC-FR-NBVE: migration running names the step", async () => {
    await renderWith(withMigration({ state: "running", step: "Copying tasks" }));
    expect(
      await screen.findByRole("button", {
        name: "Moving tasks to the synthesis branch: Copying tasks",
      }),
    ).toBeInTheDocument();
  });

  it("SSC-FR-NBVE: migration blocked shows the message of the blocker", async () => {
    await renderWith(
      withMigration({
        state: "blocked",
        blocker: {
          code: "uncommitted_changes",
          message: "The project has changes that are not committed",
          action: "Commit or stash them.",
        },
      }),
    );
    expect(
      await screen.findByRole("button", {
        name: "The project has changes that are not committed",
      }),
    ).toBeInTheDocument();
  });

  it.each([
    ["conflict", "Tasks conflict with the remote"],
    ["failed", "Tasks not pushed, will retry"],
    ["pushing", "Pushing tasks"],
  ] as const)("SSC-FR-NBVE: sync %s reads %s", async (state, words) => {
    await renderWith(withSync({ state }));
    expect(await screen.findByRole("status")).toHaveTextContent(words);
  });

  it("SSC-FR-NBVE: a running migration wins over a failed sync", async () => {
    await renderWith({
      migration: { state: "running", step: "Pushing the branch" },
      sync: { state: "failed", pendingCommits: 2 },
    });
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Moving tasks to the synthesis branch: Pushing the branch",
    );
  });

  it("SSC-FR-NBVE: a conflict wins over a failed push count", async () => {
    await renderWith(withSync({ state: "conflict", pendingCommits: 4 }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "Tasks conflict with the remote",
    );
  });

  it("SSC-FR-RJHO: pending shows the count of changes", async () => {
    await renderWith(withSync({ state: "pending", pendingCommits: 3 }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      "3 changes not pushed",
    );
  });

  it("SSC-FR-RJHO: pending with one change uses the singular", async () => {
    await renderWith(withSync({ state: "pending", pendingCommits: 1 }));
    expect(await screen.findByRole("status")).toHaveTextContent(
      /^1 change not pushed$/,
    );
  });

  it.each([
    [1, "1 task only on this machine"],
    [3, "3 tasks only on this machine"],
  ])("SSC-FR-UJQC: %i held tasks", async (heldTasks, words) => {
    await renderWith(withSync({ state: "synced", heldTasks }));
    expect((await screen.findByRole("status")).textContent).toBe(words);
  });

  it("SSC-FR-RJHO, SSC-FR-UJQC: pending with no commit falls through to the held tasks", async () => {
    await renderWith(withSync({ state: "pending", pendingCommits: 0, heldTasks: 1 }));
    expect((await screen.findByRole("status")).textContent).toBe("1 task only on this machine");
  });

  it("SSC-FR-NBVE: waiting wins over held tasks", async () => {
    await renderWith(withSync({ state: "waiting", heldTasks: 1 }));
    expect((await screen.findByRole("status")).textContent).toBe("A newer task waits");
  });

  it("SSC-FR-NBVE: old copies name the branch that tracks them", async () => {
    await renderWith(withOldCopies());
    expect(await screen.findByRole("status")).toHaveTextContent(
      /^Old task copies on origin\/main$/,
    );
  });

  it.each([
    ["conflict", "Tasks conflict with the remote"],
    ["failed", "Tasks not pushed, will retry"],
    ["pushing", "Pushing tasks"],
    ["pending", "2 changes not pushed"],
    ["waiting", "A newer task waits"],
    ["local_only", "Old task copies on origin/main"],
  ] as const)("SSC-FR-NBVE: with old copies, sync %s reads %s", async (state, words) => {
    await renderWith({ ...withOldCopies(), sync: { state, pendingCommits: 2, heldTasks: 1 } });
    expect((await screen.findByRole("status")).textContent).toBe(words);
  });
});

describe("SynthesisStatusControl silence (SSC-FR-AXMD)", () => {
  it.each([
    ["none and synced", QUIET],
    ["unavailable", withSync({ state: "unavailable" })],
    ["local only", withSync({ state: "local_only" })],
    ["migration done", withMigration({ state: "done" })],
    ["migration adopted", withMigration({ state: "adopted" })],
  ] as const)("SSC-FR-AXMD: %s renders no element of the control", async (_name, status) => {
    await renderWith(status);
    // The read has been asked; let its answer settle before the absence check.
    await vi.waitFor(() => expect(bus.count("synthesis-status-changed")).toBe(1));
    await act(async () => {});
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.queryByTestId("chrome-synthesis-status")).not.toBeInTheDocument();
  });
});

describe("SynthesisStatusControl live region (SSC-FR-DLFI)", () => {
  it("SSC-FR-DLFI: the text sits in a polite status region and opens nothing by itself", async () => {
    await renderWith(withSync({ state: "failed" }));
    const region = await screen.findByRole("status");
    expect(region).toHaveAttribute("aria-live", "polite");
    expect(region).toHaveTextContent("Tasks not pushed, will retry");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(document.activeElement).toBe(document.body);
  });
});
