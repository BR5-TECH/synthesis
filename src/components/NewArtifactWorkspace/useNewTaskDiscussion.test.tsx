/**
 * Discuss on a proposed task (`DCR-task-change-review.md` DCR-FR-AMLR) and
 * the opening composer it starts (`OpenDiscussion`).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, renderHook, screen } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { useHunkDiscussion } from "./useHunkDiscussion";
import { useNewTaskDiscussRoute } from "./useNewTaskDiscussRoute";
import { discussNewTask } from "../../state/decompositionRoutes";
import { noteNewTaskChanged, resetNewTaskProposals } from "../../state/newTaskProposals";
import { resetTaskDiscussions } from "../../state/taskDiscussion";
import { clearAllDiscussionSessions, getDiscussionSession } from "../../state/discussionSession";
import { resetLogBufferForTest } from "../../logging";
import { otherCommand } from "../../test/invokeMocks";
import { TaskPreviewView } from "../TaskPreview";
import type { Discussion, NewTaskProposal } from "../../types";

const PROPOSAL: NewTaskProposal = {
  id: "p1",
  setId: "s",
  draftId: "d1",
  name: "relay-auth",
  position: 2,
  total: 3,
  agent: { kind: "agent", agentId: "a1", handle: "arch" },
  rationale: "why",
  threadId: "t1",
  commentId: "c1",
  state: "pending",
  revision: 1,
  createdAt: "2026-01-01T00:00:00Z",
};

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => otherCommand(cmd));
  resetTaskDiscussions();
  clearAllDiscussionSessions();
  resetNewTaskProposals();
  resetLogBufferForTest();
});
afterEach(cleanup);

function mount(discussions: Discussion[] = []) {
  const selectDiscussion = vi.fn();
  const focusComposer = vi.fn();
  const hook = renderHook(() => {
    const h = useHunkDiscussion({
      taskId: "d1",
      proposal: undefined,
      discussions,
      selectDiscussion,
      focusComposer,
    });
    useNewTaskDiscussRoute("d1", h.discussNewTask);
    return h;
  });
  return { hook, selectDiscussion, focusComposer };
}

describe("Discuss on a proposed task", () => {
  it("DCR-FR-AMLR: opens the composer of a new discussion seeded with the agent's tag and a new_task_subject", () => {
    noteNewTaskChanged({ taskId: "d1", proposal: PROPOSAL, cause: "recorded" });
    const { hook, focusComposer } = mount();
    act(() => discussNewTask("d1", "p1"));
    expect(hook.result.current.opening).toEqual({
      reference: { kind: "newDraftSubject", proposalId: "p1", draftId: "d1" },
      position: 2,
      total: 3,
    });
    expect(getDiscussionSession("task:d1").body).toBe("@arch ");
    expect(focusComposer).toHaveBeenCalled();
    expect(invokeMock.mock.calls.filter((c) => c[0] !== "append_log_records")).toHaveLength(0);
  });

  it("DCR-FR-AMLR: a discussion that exists is shown instead of a second", () => {
    noteNewTaskChanged({ taskId: "d1", proposal: PROPOSAL, cause: "recorded" });
    const existing: Discussion = {
      id: "t9",
      target: { kind: "draft", draftId: "d1" },
      fragmentTarget: null,
      resolved: true,
      createdAt: "",
      updatedAt: "",
      comments: [
        {
          id: "c",
          author: { kind: "agent", agentId: "a1", handle: "arch" },
          body: "x",
          quotes: [],
          attachments: [{ kind: "newDraftSubject", proposalId: "p1", draftId: "d1" }],
          createdAt: "",
        },
      ],
    };
    const { hook, selectDiscussion } = mount([existing]);
    act(() => discussNewTask("d1", "p1"));
    expect(selectDiscussion).toHaveBeenCalledWith("t9");
    expect(hook.result.current.opening).toBeNull();
  });
});

describe("The task preview tab", () => {
  it("DCR-FR-HWLA, DCR-FR-RJZP, NAW-FR-ASOA: shows the body read-only, re-reads on an update, and creates nothing", async () => {
    let body = "# First body";
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "load_new_task_proposal_body" ? Promise.resolve({ body }) : otherCommand(cmd),
    );
    noteNewTaskChanged({ taskId: "d1", proposal: PROPOSAL, cause: "recorded" });
    render(<TaskPreviewView proposalId="p1" label="relay-auth" />);
    expect(await screen.findByText("First body")).toBeInTheDocument();
    expect(screen.getByTestId("task-preview")).toHaveTextContent("Part 2 of 3");
    expect(screen.getByRole("document")).toHaveAttribute("aria-readonly", "true");
    body = "# Second body";
    act(() =>
      noteNewTaskChanged({ taskId: "d1", proposal: { ...PROPOSAL, revision: 2 }, cause: "updated" }),
    );
    expect(await screen.findByText("Second body")).toBeInTheDocument();
    const commands = invokeMock.mock.calls.map((c) => c[0]);
    expect(commands.filter((c) => c === "create_task")).toHaveLength(0);
  });
});
