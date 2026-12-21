/**
 * The draft tab's column shows the discussion the author left it on after a
 * tab switch (`../../specifications/ui/DDS-draft-discussion.md` DDS-FR-WTNQ).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { discussionThread, makeStubs, renderWorkspace } from "../test/newArtifactFixtures";
import type { Participant } from "../types";
import { hunkCandidateBuffers } from "../state/candidateBuffers";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetDiscussionFocus } from "../state/discussionFocus";
import {
  discussionRailState,
  draftColumn,
  patchDiscussionRail,
  resetDiscussionColumns,
} from "../state/discussionColumn";
import { resetLogBufferForTest } from "../logging";

const { stubDiscussions } = makeStubs(invokeMock);
const ME = { kind: "human", login: "raver119" } as Participant;

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
  hunkCandidateBuffers.clear();
  resetDraftDiscussions();
  resetDiscussionColumns();
  resetLayoutPreferencesCache();
  clearAllDiscussionSessions();
  resetDiscussionFocus();
  stubDiscussions({
    existing: [
      discussionThread("disc-1", [{ id: "c1", author: ME, body: "first" }]),
      discussionThread("disc-2", [{ id: "c2", author: ME, body: "second" }]),
    ],
  });
});

afterEach(cleanup);

describe("the draft tab keeps its discussion (DDS-FR-WTNQ)", () => {
  it("DDS-FR-WTNQ, CVP-FR-47: the discussion the author chose shows again after a tab switch", async () => {
    const { view } = renderWorkspace();
    const column = await screen.findByTestId("draft-discussion-column");
    await within(column).findByTestId("comment-thread-disc-1");
    const tabs = within(column).getAllByRole("tab");
    await userEvent.click(tabs[1]);
    await within(column).findByTestId("comment-thread-disc-2");
    view.unmount();

    renderWorkspace();
    const again = await screen.findByTestId("draft-discussion-column");
    expect(await within(again).findByTestId("comment-thread-disc-2")).toBeInTheDocument();
    expect(within(again).queryByTestId("comment-thread-disc-1")).toBeNull();
  });

  it("DDS-FR-WTNQ, CVP-FR-49: a project switch gives the tab its first discussion again", async () => {
    const { view } = renderWorkspace();
    const column = await screen.findByTestId("draft-discussion-column");
    await within(column).findByTestId("comment-thread-disc-1");
    await userEvent.click(within(column).getAllByRole("tab")[1]);
    await within(column).findByTestId("comment-thread-disc-2");
    view.unmount();
    expect(discussionRailState(draftColumn("d1")).selectedThreadId).toBe("disc-2");
    resetDiscussionColumns();

    renderWorkspace();
    const again = await screen.findByTestId("draft-discussion-column");
    expect(await within(again).findByTestId("comment-thread-disc-1")).toBeInTheDocument();
  });

  it("DDS-FR-WTNQ: a kept discussion that no longer exists gives the first open discussion", async () => {
    patchDiscussionRail(draftColumn("d1"), { selectedThreadId: "gone" });
    renderWorkspace();
    const column = await screen.findByTestId("draft-discussion-column");
    expect(await within(column).findByTestId("comment-thread-disc-1")).toBeInTheDocument();
  });

  it("DDS-FR-WTNQ, DDS-FR-QMBC: a kept discussion that was resolved shows through the expanded disclosure", async () => {
    stubDiscussions({
      existing: [
        discussionThread("disc-1", [{ id: "c1", author: ME, body: "first" }]),
        { ...discussionThread("disc-2", [{ id: "c2", author: ME, body: "second" }]), resolved: true },
      ],
    });
    patchDiscussionRail(draftColumn("d1"), { selectedThreadId: "disc-2" });
    renderWorkspace();
    const column = await screen.findByTestId("draft-discussion-column");
    expect(await within(column).findByTestId("comment-thread-disc-2")).toBeInTheDocument();
    expect(within(column).getByRole("button", { name: /1 resolved/ })).toHaveAttribute("aria-expanded", "true");
  });

  it("DDS-FR-WTNQ, CMT-FR-17: after the only open discussion is resolved, a tab switch brings the tab back on the empty panel", async () => {
    stubDiscussions({
      existing: [discussionThread("disc-1", [{ id: "c1", author: ME, body: "first" }])],
    });
    // The author chose this discussion before, as a click on its tab does.
    patchDiscussionRail(draftColumn("d1"), { selectedThreadId: "disc-1" });
    const { view } = renderWorkspace();
    const column = await screen.findByTestId("draft-discussion-column");
    await within(column).findByTestId("comment-thread-disc-1");
    await userEvent.click(
      await within(screen.getByTestId("discussion-header-actions")).findByRole("button", {
        name: "Discussion actions",
      }),
    );
    await userEvent.click(screen.getByRole("menuitem", { name: "Mark resolved" }));
    const disclosure = await within(
      await screen.findByTestId("draft-discussion-column"),
    ).findByRole("button", { name: /1 resolved/ });
    expect(disclosure).toHaveAttribute("aria-expanded", "false");
    await waitFor(() =>
      expect(discussionRailState(draftColumn("d1")).selectedThreadId).toBeNull(),
    );
    view.unmount();

    renderWorkspace();
    const again = await screen.findByTestId("draft-discussion-column");
    expect(await within(again).findByRole("button", { name: /1 resolved/ })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    expect(within(again).queryByTestId("comment-thread-disc-1")).toBeNull();
  });

  it("DDS-FR-WTNQ, CMT-FR-17: after one of two open discussions is resolved, the tab comes back on the other, with the disclosure collapsed", async () => {
    // The author chose this discussion before, as a click on its tab does.
    patchDiscussionRail(draftColumn("d1"), { selectedThreadId: "disc-1" });
    const { view } = renderWorkspace();
    const column = await screen.findByTestId("draft-discussion-column");
    await within(column).findByTestId("comment-thread-disc-1");
    await userEvent.click(
      await within(screen.getByTestId("discussion-header-actions")).findByRole("button", {
        name: "Discussion actions",
      }),
    );
    await userEvent.click(screen.getByRole("menuitem", { name: "Mark resolved" }));
    await within(await screen.findByTestId("draft-discussion-column")).findByTestId(
      "comment-thread-disc-2",
    );
    view.unmount();

    renderWorkspace();
    const again = await screen.findByTestId("draft-discussion-column");
    expect(await within(again).findByTestId("comment-thread-disc-2")).toBeInTheDocument();
    expect(within(again).queryByTestId("comment-thread-disc-1")).toBeNull();
    expect(within(again).getByRole("button", { name: /1 resolved/ })).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });
});
