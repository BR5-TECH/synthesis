/**
 * The discussion column when a read of its discussions failed
 * (`../../specifications/ui/CMT-comments.md` CMT-FR-ESNG, CMT-FR-ZZSU).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

import { resetLogBufferForTest } from "../logging";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { resetLayoutPreferencesCache } from "../state/layoutPreferences";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { CONTEXT_ESTIMATE, otherCommand } from "../test/invokeMocks";
import { columnElement, discussionSaying } from "../test/draftDiscussionFixtures";
import { COMMENTS_LOAD_FAILED, DISCUSSIONS_LOAD_FAILED } from "./loadFailureText";
import { discussionsLoadFailures } from "./DraftDiscussion";

const EMPTY_STATEMENT = "Nothing has been said about this change yet.";

beforeEach(() => {
  resetLogBufferForTest();
  resetDraftDiscussions();
  resetLayoutPreferencesCache();
  clearAllDiscussionSessions();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "estimate_discussion_context"
      ? Promise.resolve(CONTEXT_ESTIMATE)
      : cmd === "list_agent_turns" ||
          cmd === "list_recoverable_agent_turn_failures" ||
          cmd === "list_agent_turn_image_notices"
        ? Promise.resolve([])
        : otherCommand(cmd),
  );
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("a failed read in the discussion column (CMT-FR-ESNG, CMT-FR-ZZSU)", () => {
  it("CMT-FR-ESNG: the line and Retry stand where the empty statement would, and the composer stays", async () => {
    const retry = vi.fn();
    render(
      columnElement({
        discussions: [],
        loadFailures: discussionsLoadFailures({ loadFailed: true, retryLoad: retry }),
      }),
    );

    const statement = document.querySelector(".dds-open__statement") as HTMLElement;
    const line = within(statement).getByRole("alert");
    expect(line).toHaveTextContent(DISCUSSIONS_LOAD_FAILED);
    expect(screen.queryByText(EMPTY_STATEMENT)).not.toBeInTheDocument();
    // The opening composer stays available.
    expect(screen.getByRole("textbox", { name: "Discuss this change" })).toBeInTheDocument();

    await userEvent.click(within(line).getByRole("button", { name: "Retry" }));
    expect(retry).toHaveBeenCalledTimes(1);
  });

  it("CMT-FR-ESNG: with no failure the empty statement shows", () => {
    render(
      columnElement({
        discussions: [],
        loadFailures: discussionsLoadFailures({ loadFailed: false, retryLoad: vi.fn() }),
      }),
    );
    expect(screen.getByText(EMPTY_STATEMENT)).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("CMT-FR-ZZSU, CMT-FR-ESNG: with a discussion on screen, each failed read stands at the head of the body", async () => {
    const retryComments = vi.fn();
    render(
      columnElement({
        discussions: [discussionSaying("disc-1", ["opening"])],
        loadFailures: [
          { key: "comments", line: COMMENTS_LOAD_FAILED, onRetry: retryComments },
          ...discussionsLoadFailures({ loadFailed: true, retryLoad: vi.fn() }),
        ],
      }),
    );

    const failures = screen.getByTestId("discussion-load-failures");
    const lines = within(failures).getAllByRole("alert");
    expect(lines.map((l) => l.textContent)).toEqual([
      expect.stringContaining(COMMENTS_LOAD_FAILED),
      expect.stringContaining(DISCUSSIONS_LOAD_FAILED),
    ]);
    // The discussion that was read still shows.
    expect(screen.getByText("opening")).toBeInTheDocument();

    await userEvent.click(within(lines[0]).getByRole("button", { name: "Retry" }));
    expect(retryComments).toHaveBeenCalledTimes(1);
  });
});
