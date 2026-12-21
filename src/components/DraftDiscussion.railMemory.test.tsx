/**
 * The column keeps what the author chose in its rail when its tab is switched
 * away and back (`../../specifications/ui/DDS-draft-discussion.md`
 * DDS-FR-WTNQ; `../../specifications/ui/CVP-conversation-presentation.md`
 * CVP-FR-47). A tab switch unmounts the tab, so each test unmounts the column
 * and renders it again.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { resetLogBufferForTest } from "../logging";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import {
  discussionRailState,
  draftColumn,
  patchDiscussionRail,
  resetDiscussionColumns,
} from "../state/discussionColumn";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import { forgetThreads, heldThreads } from "../state/conversationThreads";
import { DRAFT, columnElement, discussionSaying } from "../test/draftDiscussionFixtures";

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "append_log_records") return undefined;
    return Promise.reject(new Error(`unexpected command ${cmd}`));
  });
  resetLogBufferForTest();
  resetDraftDiscussions();
  resetDiscussionColumns();
  resetLayoutPreferencesCache();
  for (const d of heldThreads()) forgetThreads([d.id]);
});

afterEach(cleanup);

const newDiscussion = () => screen.getByTestId("discussion-new");
const disclosure = () => screen.getByRole("button", { name: /resolved/ });

describe("the rail of a column survives a tab switch (DDS-FR-WTNQ)", () => {
  it("DDS-FR-WTNQ: an open opening composer is open again after the tab comes back", async () => {
    const view = render(columnElement());
    await screen.findByTestId("comment-thread-disc-1");
    await userEvent.click(newDiscussion());
    expect(newDiscussion()).toHaveAttribute("data-active", "true");
    view.unmount();

    render(columnElement());
    await waitFor(() => expect(newDiscussion()).toHaveAttribute("data-active", "true"));
    expect(screen.queryByTestId("comment-thread-disc-1")).toBeNull();
  });

  it("DDS-FR-WTNQ, CMT-FR-17: an expanded resolved disclosure is expanded again after the tab comes back", async () => {
    const discussions = [
      discussionSaying("disc-1", ["open"]),
      { ...discussionSaying("disc-2", ["settled"]), resolved: true },
    ];
    const view = render(columnElement({ discussions }));
    await userEvent.click(await screen.findByRole("button", { name: /1 resolved/ }));
    expect(disclosure()).toHaveAttribute("aria-expanded", "true");
    view.unmount();

    render(columnElement({ discussions }));
    expect(await screen.findByRole("button", { name: /1 resolved/ })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(screen.getAllByRole("tab")).toHaveLength(2);
  });

  it("DDS-FR-WTNQ, CMT-FR-17: resolving the selected discussion clears the kept selection, so the tab comes back on the empty panel", async () => {
    act(() => patchDiscussionRail(draftColumn(DRAFT), { selectedThreadId: "disc-1" }));
    const open = [discussionSaying("disc-1", ["open"])];
    const onSetResolved = vi.fn(async () => {});
    const view = render(
      columnElement({ discussions: open, selectedThreadId: "disc-1", onSetResolved }),
    );
    await userEvent.click(
      await within(await screen.findByTestId("discussion-header-actions")).findByRole("button", {
        name: "Discussion actions",
      }),
    );
    await userEvent.click(screen.getByRole("menuitem", { name: "Mark resolved" }));
    expect(onSetResolved).toHaveBeenCalledWith("disc-1", true);
    await waitFor(() =>
      expect(discussionRailState(draftColumn(DRAFT)).selectedThreadId).toBeNull(),
    );
    view.unmount();

    const settled = [{ ...open[0]!, resolved: true }];
    render(columnElement({ discussions: settled, selectedThreadId: null }));
    expect(await screen.findByRole("button", { name: /1 resolved/ })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(screen.queryByTestId("comment-thread-disc-1")).toBeNull();
    expect(discussionRailState(draftColumn(DRAFT)).showResolved).toBe(false);
  });

  it("DDS-FR-WTNQ, CMT-FR-17: resolving the selected discussion keeps the selection while the resolved disclosure is expanded", async () => {
    act(() =>
      patchDiscussionRail(draftColumn(DRAFT), { selectedThreadId: "disc-1", showResolved: true }),
    );
    const discussions = [
      discussionSaying("disc-1", ["one"]),
      { ...discussionSaying("disc-2", ["settled"]), resolved: true },
    ];
    const onSetResolved = vi.fn(async () => {});
    render(columnElement({ discussions, selectedThreadId: "disc-1", onSetResolved }));
    await userEvent.click(
      await within(await screen.findByTestId("discussion-header-actions")).findByRole("button", {
        name: "Discussion actions",
      }),
    );
    await userEvent.click(screen.getByRole("menuitem", { name: "Mark resolved" }));
    await waitFor(() => expect(onSetResolved).toHaveBeenCalledWith("disc-1", true));
    // Let the wrapper finish after the host call, so the check below is not
    // taken before the point where it would clear the selection.
    await act(async () => {});
    expect(discussionRailState(draftColumn(DRAFT)).selectedThreadId).toBe("disc-1");
  });

  it("DDS-FR-WTNQ, DDS-FR-QMBC: a selection that changes to a resolved discussion still opens the disclosure", async () => {
    const discussions = [
      discussionSaying("disc-1", ["open"]),
      { ...discussionSaying("disc-2", ["settled"]), resolved: true },
    ];
    const view = render(columnElement({ discussions, selectedThreadId: "disc-1" }));
    await screen.findByTestId("comment-thread-disc-1");
    view.rerender(columnElement({ discussions, selectedThreadId: "disc-2" }));
    expect(await screen.findByTestId("comment-thread-disc-2")).toBeInTheDocument();
    expect(disclosure()).toHaveAttribute("aria-expanded", "true");
  });

  it("DDS-FR-WTNQ: a composer cancelled before the switch stays closed after it", async () => {
    const onCancelOpening = vi.fn();
    const view = render(columnElement({ onCancelOpening }));
    await screen.findByTestId("comment-thread-disc-1");
    await userEvent.click(newDiscussion());
    await userEvent.click(await screen.findByRole("button", { name: /cancel/i }));
    expect(onCancelOpening).toHaveBeenCalled();
    expect(discussionRailState(draftColumn(DRAFT)).composing).toBe(false);
    view.unmount();

    render(columnElement({ onCancelOpening }));
    expect(await screen.findByTestId("comment-thread-disc-1")).toBeInTheDocument();
  });

  it("DDS-FR-WTNQ, SMP-FR-AUFA: a host that holds the composer and the disclosure itself wins over the kept state", async () => {
    act(() => patchDiscussionRail(draftColumn(DRAFT), { composing: true, showResolved: true }));
    const discussions = [
      discussionSaying("disc-1", ["open"]),
      { ...discussionSaying("disc-2", ["settled"]), resolved: true },
    ];
    render(columnElement({ discussions, composing: false, showResolved: false }));
    expect(await screen.findByTestId("comment-thread-disc-1")).toBeInTheDocument();
    expect(newDiscussion()).toHaveAttribute("data-active", "false");
    expect(disclosure()).toHaveAttribute("aria-expanded", "false");
  });

  it("DDS-FR-WTNQ, CVP-FR-49: after a project switch the column comes back with its defaults", async () => {
    const view = render(columnElement());
    await screen.findByTestId("comment-thread-disc-1");
    await userEvent.click(newDiscussion());
    view.unmount();
    expect(discussionRailState(draftColumn(DRAFT)).composing).toBe(true);
    act(() => resetDiscussionColumns());

    render(columnElement());
    expect(await screen.findByTestId("comment-thread-disc-1")).toBeInTheDocument();
    expect(newDiscussion()).toHaveAttribute("data-active", "false");
  });
});
