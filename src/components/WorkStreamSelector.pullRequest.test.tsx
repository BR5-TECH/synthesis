/**
 * The Create a PR action of a stream row
 * (`../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-KHGP,
 * WSS-FR-EPCH, WSS-FR-XZRD, WSS-FR-LRFG, WSS-FR-BDMU).
 *
 * The window itself is the shell's and has its own tests
 * (`CreatePullRequestWindow.test.tsx`); this file is about what the row offers
 * and what it hands the shell.
 */

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { WorkStreamSelector } from "./WorkStreamSelector";
import type { WorkStreamSummary } from "../types";
import { summary, updateRecord } from "../test/streamFixtures";
import { resetLogBufferForTest } from "../logging";
import { resetOpenPullRequestsForTest } from "../state/openPullRequests";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));

function backend(streams: WorkStreamSummary[]) {
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "list_work_streams") return streams;
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
}

const onCreatePullRequest = vi.fn();

async function openRow(streams: WorkStreamSummary[]) {
  backend(streams);
  render(
    <WorkStreamSelector
      inRepository
      activeBranch="main"
      onOpen={vi.fn()}
      onActivate={vi.fn(async () => ({ ok: true as const }))}
      onOpenChanges={vi.fn()}
      onOpenRun={vi.fn()}
      onCreatePullRequest={onCreatePullRequest}
    />,
  );
  await userEvent.click(await screen.findByTestId("stream-selector"));
  const menu = await screen.findByTestId("stream-menu");
  return within(menu).getByTestId("stream-row-w1");
}

beforeEach(() => {
  resetLogBufferForTest();
  resetOpenPullRequestsForTest();
  invokeMock.mockReset();
  onCreatePullRequest.mockReset();
});
afterEach(cleanup);

describe("Create a PR on a stream row", () => {
  it("CPR-FR-IWDK: the row goes with the dropdown, so the window opens from the Work streams control and gives focus back to it", async () => {
    let focusedAtOpen: Element | null = null;
    onCreatePullRequest.mockImplementation(() => {
      focusedAtOpen = document.activeElement;
    });
    const row = await openRow([summary({}, { aheadOfBase: 2 })]);
    await userEvent.click(within(row).getByTestId("stream-create-pr-w1"));
    await waitFor(() => expect(onCreatePullRequest).toHaveBeenCalledTimes(1));
    expect(focusedAtOpen).toBe(screen.getByTestId("stream-selector"));
  });

  it("WSS-FR-KHGP, WSS-FR-XZRD: opens the window with the stream's branch, its base branch and its name, and closes the dropdown first", async () => {
    const row = await openRow([summary({}, { aheadOfBase: 2 })]);
    await userEvent.click(within(row).getByTestId("stream-create-pr-w1"));

    await waitFor(() => expect(onCreatePullRequest).toHaveBeenCalled());
    expect(onCreatePullRequest).toHaveBeenCalledWith({
      head: "synthesis-work/stream/editor-work",
      base: "main",
      title: "editor work",
    });
    expect(screen.queryByTestId("stream-menu")).toBeNull();
    // The row starts no request and reads no repository itself.
    expect(invokeMock.mock.calls.map((c) => c[0])).not.toContain("create_pull_request");
    expect(invokeMock.mock.calls.map((c) => c[0])).not.toContain("get_pull_request_head_state");
  });

  it.each([
    ["holds nothing its base lacks", {}, "Nothing to propose: this stream holds no commit that main lacks."],
    ["cannot be compared with its base", { baseTipRevision: "" }, "This stream cannot be compared with main."],
  ])("WSS-FR-EPCH, WSS-FR-LRFG, WSS-FR-RWLB: a stream that %s keeps the button, which says why and starts nothing", async (_state, over, reason) => {
    const row = await openRow([summary({}, { aheadOfBase: 0, ...over })]);
    const button = within(row).getByTestId("stream-create-pr-w1");
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveAccessibleDescription(reason);

    act(() => button.focus());
    expect(button).toHaveFocus();
    expect(within(row).getByRole("tooltip")).toHaveTextContent(`Create a PR${reason}`);
    await userEvent.click(button);
    // The stack read is the first thing an available button starts.
    expect(invokeMock.mock.calls.map((c) => c[0])).not.toContain("get_branch_stack");
    expect(onCreatePullRequest).not.toHaveBeenCalled();
  });

  it("WSS-FR-EPCH, WSS-FR-BDMU: a stream whose update is running offers Cancel update alone", async () => {
    const row = await openRow([
      summary({}, { aheadOfBase: 2, behindBase: 1, update: updateRecord("running") }),
    ]);
    expect(within(row).getByTestId("stream-badge-w1")).toHaveTextContent("Updating");
    expect(within(row).getAllByRole("button").map((b) => b.textContent)).toEqual(["Cancel update"]);
  });
});
