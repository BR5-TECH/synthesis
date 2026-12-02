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
