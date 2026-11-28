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

async function choose(name: "New stream" | "Temporary stream") {
  await screen.findByTestId("graduation-destination");
  await userEvent.click(screen.getByRole("radio", { name }));
}

describe("a failed read of the branches (GSD-FR-YCOM)", () => {
  it("GSD-FR-YCOM: New stream states the failure under Created from, and its confirm is unavailable with that reason", async () => {
    branchesFail = true;
    draw();
    await choose("New stream");
    await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "logs");

    const line = await screen.findByTestId("graduation-new-stream-branches-failed");
    expect(line).toHaveTextContent("The branches could not be read.");
    expect(screen.getByRole("combobox", { name: "Created from" })).toHaveAttribute(
      "aria-describedby",
      line.id,
    );
    expect(confirm()).toBeDisabled();
    expect(confirm().getAttribute("aria-describedby") ?? "").toContain(line.id);
    // No run can start, so the dialog does not say that one starts at once.
    expect(screen.queryByText("The stream is free, so the run starts at once.")).not.toBeInTheDocument();
  });

  it("GSD-FR-YCOM: Temporary stream's confirm is unavailable with that reason too", async () => {
    branchesFail = true;
    draw();
    await choose("Temporary stream");

    const line = await screen.findByTestId("graduation-new-stream-branches-failed");
    expect(confirm()).toBeDisabled();
    expect(confirm().getAttribute("aria-describedby") ?? "").toContain(line.id);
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
      .filter((r) => r.message === "branches for a new stream could not be read");
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
  });

  it("GSD-FR-YCOM, GSD-FR-QGTC: with the branches read, no failure shows and the confirm is available", async () => {
    draw();
    await choose("New stream");
    await userEvent.type(screen.getByRole("textbox", { name: "Name" }), "logs");

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Created from" })).toHaveValue("main"));
    expect(screen.queryByTestId("graduation-new-stream-branches-failed")).not.toBeInTheDocument();
    await waitFor(() => expect(confirm()).toBeEnabled());
    expect(confirm().getAttribute("aria-describedby") ?? "").not.toContain(BRANCHES_FAILED_ID);
    expect(screen.getByRole("combobox", { name: "Created from" })).not.toHaveAttribute("aria-describedby");
    expect(screen.getByText("The stream is free, so the run starts at once.")).toBeInTheDocument();
  });
});
