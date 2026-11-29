/**
 * A conversation tab whose read of its discussion fails
 * (`CVP-conversation-presentation.md` CVP-FR-53, CVP-FR-EHDA).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (..._args: unknown[]) => () => {}),
  emit: vi.fn(async () => {}),
}));

import { ConversationTabView } from "./ConversationTabView";
import {
  clearConversationThreads,
  ensureThreadLoaded,
  threadIsMissing,
} from "../state/conversationThreads";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetDiscussionFocus } from "../state/discussionFocus";
import { resetOwnerAvailability } from "../state/ownerAvailability";
import { resetSharedCommentIdentity } from "../hooks/useSharedCommentIdentity";
import { resetLogBufferForTest } from "../logging";
import { resetProjectIdentity } from "../state/projectIdentity";
import type { Discussion, Tab } from "../types";

const human = { kind: "human", login: "raver119" } as const;

const thread: Discussion = {
  id: "d1",
  target: { kind: "note", noteId: "n1" },
  fragmentTarget: null,
  comments: [
    { id: "c1", author: human, body: "first", quotes: [], attachments: [], createdAt: "2026-02-01T00:00:00Z" },
  ],
  resolved: false,
  createdAt: "2026-02-01T00:00:00Z",
  updatedAt: "2026-02-01T00:00:00Z",
};

const tab: Tab = {
  id: "conv:d1",
  label: "Chat: Ask legal",
  tooltip: "what legal said",
  kind: "conversation",
  threadId: "d1",
  noteId: "n1",
  ownerTarget: { kind: "note", noteId: "n1" },
  ownerLabel: "Ask legal",
  subject: "what legal said",
};

/** How many reads fail before one answers. */
let failures = 0;
/** A gate that holds each read until the test opens it, or null to answer at once. */
let gate: Promise<void> | null = null;
const reads = () => invokeMock.mock.calls.filter(([cmd]) => cmd === "read_discussion");

/** Hold the next reads until the returned function is called. */
function holdReads(): () => void {
  let open = () => {};
  gate = new Promise<void>((resolve) => {
    open = resolve;
  });
  return open;
}

beforeEach(() => {
  failures = 1;
  gate = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "read_discussion") {
      if (gate) await gate;
      if (failures > 0) {
        failures -= 1;
        throw "io_error";
      }
      return thread;
    }
    if (cmd === "resolve_comment_author_identity") return human;
    if (cmd === "list_agent_turns") return [];
    if (cmd === "append_log_records") return undefined;
    throw new Error(`unexpected command ${cmd}`);
  });
  clearConversationThreads();
  clearAllDiscussionSessions();
  resetDiscussionFocus();
  resetOwnerAvailability();
  resetSharedCommentIdentity();
  resetProjectIdentity();
  resetLogBufferForTest();
});
afterEach(cleanup);

describe("CVP-FR-EHDA: a conversation that could not be read", () => {
  it("CVP-FR-EHDA: a project close forgets a failed read, so the conversation is not missing", async () => {
    ensureThreadLoaded("d1");
    await waitFor(() => expect(threadIsMissing("d1")).toBe(true));

    clearConversationThreads();
    expect(threadIsMissing("d1")).toBe(false);
  });

  it("CVP-FR-EHDA: shows the failure with a Retry, and a render alone reads nothing again", async () => {
    const { rerender } = render(<ConversationTabView tab={tab} onOpened={vi.fn()} />);
    // While the read is out, the tab says it is loading and states no failure.
    expect(screen.getByText("Loading the conversation…")).toBeInTheDocument();
    expect(screen.queryByTestId("conversation-load-failed")).not.toBeInTheDocument();
    const line = await screen.findByTestId("conversation-load-failed");
    expect(line).toHaveTextContent("This conversation could not be read.");
    expect(within(line).getByRole("button", { name: "Retry" })).toBeInTheDocument();

    rerender(<ConversationTabView tab={{ ...tab }} onOpened={vi.fn()} />);
    rerender(<ConversationTabView tab={{ ...tab }} onOpened={vi.fn()} />);
    expect(reads()).toHaveLength(1);
  });

  it("CVP-FR-EHDA: Retry reads the conversation again and shows it", async () => {
    render(<ConversationTabView tab={tab} onOpened={vi.fn()} />);
    await screen.findByTestId("conversation-load-failed");

    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("first")).toBeInTheDocument();
    expect(screen.queryByTestId("conversation-load-failed")).not.toBeInTheDocument();
    expect(reads()).toHaveLength(2);
  });

  it("CVP-FR-EHDA: a Retry that fails shows the failure again", async () => {
    failures = 2;
    render(<ConversationTabView tab={tab} onOpened={vi.fn()} />);
    await screen.findByTestId("conversation-load-failed");

    const release = holdReads();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    // While the second read is out, the line is gone and the tab is loading.
    expect(screen.queryByTestId("conversation-load-failed")).not.toBeInTheDocument();
    expect(screen.getByText("Loading the conversation…")).toBeInTheDocument();
    await waitFor(() => expect(reads()).toHaveLength(2));

    release();
    expect(await screen.findByTestId("conversation-load-failed")).toBeInTheDocument();
    expect(screen.queryByText("Loading the conversation…")).not.toBeInTheDocument();
  });

  it("CVP-FR-EHDA: a later presentation of the same conversation reads it again", async () => {
    const first = render(<ConversationTabView tab={tab} onOpened={vi.fn()} />);
    await screen.findByTestId("conversation-load-failed");
    first.unmount();

    render(<ConversationTabView tab={tab} onOpened={vi.fn()} />);
    expect(await screen.findByText("first")).toBeInTheDocument();
    expect(reads()).toHaveLength(2);
  });
});
