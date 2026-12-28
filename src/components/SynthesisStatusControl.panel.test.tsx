import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { resetLogBufferForTest } from "../logging";
import { resetToasts, visibleToasts } from "../state/toasts";
import {
  QUIET,
  createBus,
  createInvoke,
  withMigration,
  withOldCopies,
  withSync,
} from "../test/synthesisStatusHarness";
import { questionOf } from "./Conflicts/model";
import { resetConflictsForTest } from "../state/conflicts";
import { subscribeDashboardRequests, takeDashboardRequest } from "../state/dashboardRequests";
import { conflictOf, listOf } from "../test/conflicts";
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
  resetToasts();
  resetConflictsForTest();
  bus.reset();
});
afterEach(cleanup);

async function renderOpen(status: SynthesisStatus) {
  backend = createInvoke(status);
  render(<SynthesisStatusControl />);
  const button = await screen.findByRole("button");
  await userEvent.click(button);
  return { button, panel: await screen.findByRole("dialog") };
}

const BLOCKED = withMigration({
  state: "blocked",
  step: "Checking the repository",
  blocker: {
    code: "uncommitted_changes",
    message: "The project has changes that are not committed",
    action: "Commit or stash the changes, then try again.",
  },
});

describe("SynthesisStatusControl keyboard (SSC-FR-KDZY)", () => {
  it("SSC-FR-KDZY: one button opens the panel with Enter and Space, and Escape closes it with focus on the button", async () => {
    backend = createInvoke(withSync({ state: "failed" }));
    render(<SynthesisStatusControl />);
    const button = await screen.findByRole("button");
    expect(screen.getAllByRole("button")).toHaveLength(1);

    button.focus();
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(button).toHaveAttribute("aria-expanded", "true");

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(document.activeElement).toBe(button);

    await userEvent.keyboard(" ");
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("SSC-FR-KDZY: the panel is a floating overlay and an outside pointer-down closes it", async () => {
    const { panel } = await renderOpen(withSync({ state: "failed" }));
    expect(panel).toHaveAttribute("data-floating-overlay");
    await userEvent.click(document.body);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("SSC-FR-KDZY: opening the panel calls onOverlayOpening first", async () => {
    backend = createInvoke(withSync({ state: "failed" }));
    const opening = vi.fn();
    render(<SynthesisStatusControl onOverlayOpening={opening} />);
    await userEvent.click(await screen.findByRole("button"));
    expect(opening).toHaveBeenCalledTimes(1);
  });

  it("SSC-FR-KDZY: the panel closes when the text becomes empty", async () => {
    const { panel } = await renderOpen(withSync({ state: "failed" }));
    expect(panel).toBeInTheDocument();
    bus.emit("synthesis-status-changed", { ...QUIET, projectId: "p1" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("SynthesisStatusControl details (SSC-FR-WQAN, SSC-FR-PGLB)", () => {
  it("SSC-FR-WQAN: the panel shows the sync state, reason, count, and last attempt", async () => {
    const { panel } = await renderOpen(
      withSync({
        state: "failed",
        pendingCommits: 3,
        reason: "network",
        lastAttemptAt: "2026-12-21T10:42:00Z",
      }),
    );
    expect(within(panel).getByText("Drafts are not pushed")).toBeInTheDocument();
    expect(within(panel).getByText("The remote cannot be reached")).toBeInTheDocument();
    expect(within(panel).getByText(/3 changes not pushed\./)).toBeInTheDocument();
    expect(within(panel).getByText(/Last attempt \d{2}:\d{2}/)).toBeInTheDocument();
  });

  it("SSC-FR-WQAN: the panel shows the migration state, the step, the blocker message, and its action", async () => {
    const { panel } = await renderOpen(BLOCKED);
    expect(
      within(panel).getByText(
        "The move to the synthesis branch is blocked: Checking the repository",
      ),
    ).toBeInTheDocument();
    const message = within(panel).getAllByText(
      "The project has changes that are not committed",
    );
    expect(message.length).toBeGreaterThan(0);
    expect(
      within(panel).getByText("Commit or stash the changes, then try again."),
    ).toBeInTheDocument();
  });

  it.each([
    ["no_identity", "Git has no author name or email"],
    ["auth", "The remote refused the sign-in"],
    ["network", "The remote cannot be reached"],
    ["remote_rejected", "The remote rejected the push"],
    ["remote_ref_conflict", "The remote holds a branch under synthesis/"],
    ["something_new", "The push failed"],
  ])("SSC-FR-PGLB: reason %s reads %s", async (reason, words) => {
    const { panel } = await renderOpen(withSync({ state: "failed", reason }));
    expect(within(panel).getByText(words, { selector: "p" })).toBeInTheDocument();
  });
});

describe("SynthesisStatusControl actions (SSC-FR-TUEC, SSC-FR-BOHS, SSC-FR-NMZV)", () => {
  it("SSC-FR-TUEC: blocked shows the message, then the action, then Try again, which starts the migration", async () => {
    backend = createInvoke(BLOCKED);
    backend.answer("start_synthesis_migration", () =>
      Promise.resolve(withMigration({ state: "running", step: "Copying drafts" })),
    );
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    const panel = await screen.findByRole("dialog");

    const lines = within(panel)
      .getAllByText(/./, { selector: "p, button" })
      .map((el) => el.textContent);
    const message = lines.lastIndexOf("The project has changes that are not committed");
    const action = lines.indexOf("Commit or stash the changes, then try again.");
    const retry = lines.indexOf("Try again");
    expect(message).toBeGreaterThanOrEqual(0);
    expect(action).toBeGreaterThan(message);
    expect(retry).toBeGreaterThan(action);

    await userEvent.click(within(panel).getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(backend.calls("start_synthesis_migration")).toBe(1));
    expect(await screen.findByRole("status")).toHaveTextContent("Moving drafts to the synthesis branch: Copying drafts");
  });

  it("SSC-FR-TUEC: a failed Try again shows an Error toast and logs", async () => {
    backend = createInvoke(BLOCKED);
    backend.answer("start_synthesis_migration", () => Promise.reject(new Error("boom")));
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    await userEvent.click(await screen.findByRole("button", { name: "Try again" }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0].level).toBe("Error");
    expect(visibleToasts()[0].body).not.toContain("boom");
  });

  it.each(["failed", "pending"] as const)(
    "SSC-FR-BOHS: sync %s shows Retry now, which retries the sync",
    async (state) => {
      backend = createInvoke(withSync({ state, pendingCommits: 2 }));
      backend.answer("retry_synthesis_sync", () =>
        Promise.resolve(withSync({ state: "pushing", pendingCommits: 2 })),
      );
      render(<SynthesisStatusControl />);
      await userEvent.click(await screen.findByRole("button"));
      const retry = await screen.findByRole("button", { name: "Retry now" });
      expect(retry).toBeEnabled();
      await userEvent.click(retry);
      await waitFor(() => expect(backend.calls("retry_synthesis_sync")).toBe(1));
      expect(await screen.findByRole("status")).toHaveTextContent("Pushing drafts");
    },
  );

  it("SSC-FR-BOHS: Retry now is disabled while sync is pushing", async () => {
    const { panel } = await renderOpen(withSync({ state: "pushing", pendingCommits: 2 }));
    expect(within(panel).getByRole("button", { name: "Retry now" })).toBeDisabled();
  });

  it("SSC-FR-NMZV: conflicts stand first, a row and Decide now open the panel, and Later closes the details", async () => {
    const one = conflictOf({ id: "a" });
    const many = ["a", "b", "c", "d", "e"].map((id) => conflictOf({ id }));
    backend = createInvoke(withSync({ state: "synced", conflicts: 5 }));
    backend.answer("list_synthesis_conflicts", () => Promise.resolve(listOf(many)));
    const asked: string[] = [];
    const stop = subscribeDashboardRequests(() => asked.push(takeDashboardRequest()?.kind ?? ""));
    render(<SynthesisStatusControl />);
    const button = await screen.findByRole("button", { name: "5 conflicts" });
    await userEvent.click(button);
    const panel = screen.getByTestId("synthesis-status-panel");
    expect(await within(panel).findByText("You and Anna changed the same 5 things")).toBeInTheDocument();
    const rows = within(panel).getAllByRole("button", { name: new RegExp(questionOf(one)) });
    expect(rows).toHaveLength(4);
    expect(within(panel).getByText("1 more")).toBeInTheDocument();
    await userEvent.click(within(panel).getByRole("button", { name: "Later" }));
    expect(screen.queryByTestId("synthesis-status-panel")).not.toBeInTheDocument();
    expect(asked).toEqual([]);
    await userEvent.click(button);
    await userEvent.click(screen.getByRole("button", { name: "Decide now" }));
    expect(asked).toEqual(["conflicts"]);
    // A notice alone has the same way, with no decision.
    cleanup();
    resetConflictsForTest();
    backend = createInvoke(withSync({ state: "synced", conflicts: 0, notices: 1 }));
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button", { name: "Your change was replaced" }));
    await userEvent.click(screen.getByRole("button", { name: "See what changed" }));
    expect(asked).toEqual(["conflicts", "conflicts"]);
    stop();
  });
});

describe("SynthesisStatusControl old copies (SSC-FR-MJKT, SSC-FR-YVOA, SSC-FR-KEGU)", () => {
  const MAKE = "Make a removal branch";

  it.each([
    [234, "234 old copies"],
    [1, "1 old copy"],
  ])("SSC-FR-MJKT: with %i the panel says where the drafts are and what stays", async (count, words) => {
    const { panel } = await renderOpen(withOldCopies({ count }));
    expect(
      within(panel).getByText(
        `Your drafts are safe on the synthesis branch. origin/main still tracks ${words} that the application does not use.`,
      ),
    ).toBeInTheDocument();
  });

  it("SSC-FR-YVOA, SSC-FR-KEGU: the button makes the branch once, then the panel names it", async () => {
    let finish: (status: SynthesisStatus) => void = () => {};
    backend = createInvoke(withOldCopies());
    backend.answer(
      "remove_old_synthesis_copies",
      () => new Promise<SynthesisStatus>((resolve) => (finish = resolve)),
    );
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    const make = await screen.findByRole("button", { name: MAKE });
    await userEvent.click(make);
    await waitFor(() => expect(make).toBeDisabled());
    expect(backend.calls("remove_old_synthesis_copies")).toBe(1);

    finish(withOldCopies({ branch: "remove-old-synthesis-copies" }));

    expect(
      await screen.findByText(
        "The branch remove-old-synthesis-copies removes them. Open a pull request from it.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: MAKE })).not.toBeInTheDocument();
    expect(visibleToasts()).toHaveLength(0);
  });

  it("SSC-FR-YVOA: a failure shows an Error toast and leaves the button enabled", async () => {
    backend = createInvoke(withOldCopies());
    backend.answer("remove_old_synthesis_copies", () => Promise.reject(new Error("boom")));
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    await userEvent.click(await screen.findByRole("button", { name: MAKE }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0].level).toBe("Error");
    expect(visibleToasts()[0].body).not.toContain("boom");
    await waitFor(() => expect(screen.getByRole("button", { name: MAKE })).toBeEnabled());
  });

  it("SSC-FR-MJKT, SSC-FR-YVOA: a failed sync and old copies both show their action", async () => {
    const { panel } = await renderOpen({
      ...withOldCopies(),
      sync: { state: "failed", pendingCommits: 1 },
    });
    expect(within(panel).getByRole("button", { name: "Retry now" })).toBeEnabled();
    expect(within(panel).getByRole("button", { name: MAKE })).toBeEnabled();
  });

  it("SSC-FR-AXMD: the control goes when the old copies are gone", async () => {
    await renderOpen(withOldCopies());
    act(() => bus.emit("synthesis-status-changed", withMigration({ state: "done" })));
    await waitFor(() =>
      expect(screen.queryByTestId("chrome-synthesis-status")).not.toBeInTheDocument(),
    );
  });

  it("SSC-FR-MJKT: without old copies the panel says nothing about them", async () => {
    const { panel } = await renderOpen(withSync({ state: "failed" }));
    expect(within(panel).queryByText(/old cop/)).not.toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: MAKE })).not.toBeInTheDocument();
  });
});

describe("SynthesisStatusControl held drafts (SSC-FR-BDZN)", () => {
  it("SSC-FR-BDZN: Share drafts shares them, and the control goes when none is held", async () => {
    backend = createInvoke(withSync({ state: "synced", heldDrafts: 2 }));
    backend.answer("share_drafts", () =>
      Promise.resolve(withSync({ state: "synced", heldDrafts: 2 })),
    );
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    expect(
      screen.getByText("2 drafts have changes that are only on this machine."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Share drafts" }));
    await waitFor(() => expect(backend.calls("share_drafts")).toBe(1));
    act(() => bus.emit("synthesis-status-changed", withSync({ state: "synced", heldDrafts: 0 })));
    await waitFor(() =>
      expect(screen.queryByTestId("chrome-synthesis-status")).not.toBeInTheDocument(),
    );
  });

  it("SSC-FR-BDZN: a failed share shows an Error toast", async () => {
    backend = createInvoke(withSync({ state: "synced", heldDrafts: 1 }));
    backend.answer("share_drafts", () => Promise.reject(new Error("boom")));
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    await userEvent.click(screen.getByRole("button", { name: "Share drafts" }));
    await waitFor(() => expect(visibleToasts()).toHaveLength(1));
    expect(visibleToasts()[0].level).toBe("Error");
  });
});

describe("SynthesisStatusControl answers and events (SSC-FR-HYVR, SSC-FR-BDZN)", () => {
  it("SSC-FR-BDZN, SSC-FR-HYVR: the button waits for its call, and a newer event wins over the answer", async () => {
    let finish: (status: SynthesisStatus) => void = () => {};
    backend = createInvoke(withSync({ state: "synced", heldDrafts: 1 }));
    backend.answer(
      "share_drafts",
      () => new Promise<SynthesisStatus>((resolve) => (finish = resolve)),
    );
    render(<SynthesisStatusControl />);
    await userEvent.click(await screen.findByRole("button"));
    expect(
      screen.getByText("1 draft has changes that are only on this machine."),
    ).toBeInTheDocument();
    const share = screen.getByRole("button", { name: "Share drafts" });
    await userEvent.click(share);
    await waitFor(() => expect(share).toBeDisabled());

    act(() => bus.emit("synthesis-status-changed", withSync({ state: "pushing", heldDrafts: 0 })));
    expect(await screen.findByRole("status")).toHaveTextContent("Pushing drafts");
    await act(async () => finish(withSync({ state: "synced", heldDrafts: 1 })));

    expect(screen.getByRole("status")).toHaveTextContent("Pushing drafts");
    expect(screen.queryByRole("button", { name: "Share drafts" })).not.toBeInTheDocument();
  });
});
