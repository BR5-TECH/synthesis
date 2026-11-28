/**
 * A failed read of the discussions of a draft, as the discussion column of
 * the New Artifact tab shows it (`CMT-comments.md` CMT-FR-ESNG): the line
 * "Discussions could not be loaded." with Retry, never the statement of a
 * draft nobody spoke about, and the opening composer stays.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

import { discussionThread, makeStubs, renderWorkspace } from "../test/newArtifactFixtures";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetDiscussionFocus } from "../state/discussionFocus";
import { hunkCandidateBuffers } from "../state/candidateBuffers";
import { resetLogBufferForTest } from "../logging";
import type { Participant } from "../types";

const { stubDiscussions } = makeStubs(invokeMock);

/** While true, `list_discussions` rejects. */
let failing: boolean;

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  hunkCandidateBuffers.clear();
  clearAllDiscussionSessions();
  resetDiscussionFocus();
  failing = true;
  stubDiscussions({
    existing: [
      discussionThread("disc-1", [
        { id: "c1", author: { kind: "human", login: "raver119" } as Participant, body: "opening" },
      ]),
    ],
  });
  const answer = invokeMock.getMockImplementation()!;
  invokeMock.mockImplementation((cmd: string, args?: unknown) => {
    if (cmd === "append_log_records") return Promise.resolve();
    if (cmd === "list_discussions" && failing) return Promise.reject(new Error("io error: disk"));
    return answer(cmd, args);
  });
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

const failureLine = () =>
  screen.queryAllByRole("alert").find((el) => el.textContent?.includes("Discussions could not be loaded.")) ??
  null;

describe("the draft discussion column when the discussions cannot be read (CMT-FR-ESNG)", () => {
  it("CMT-FR-ESNG: the column says the discussions could not be loaded, never that nothing was said, and the composer stays", async () => {
    renderWorkspace();

    await waitFor(() => expect(failureLine()).not.toBeNull());
    expect(within(failureLine()!).getByRole("button", { name: "Retry" })).toBeInTheDocument();
    expect(screen.queryByText(/Nothing has been said about this/)).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Discuss this change" })).toBeInTheDocument();
    expect(screen.queryByTestId("comment-thread-disc-1")).not.toBeInTheDocument();
  });

  it("CMT-FR-ESNG: a Retry that answers renders the discussion", async () => {
    renderWorkspace();
    await waitFor(() => expect(failureLine()).not.toBeNull());

    failing = false;
    fireEvent.click(within(failureLine()!).getByRole("button", { name: "Retry" }));

    expect(await screen.findByTestId("comment-thread-disc-1")).toBeInTheDocument();
    expect(failureLine()).toBeNull();
  });
});
