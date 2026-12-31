/**
 * The delegation card (`DLC-delegation-card.md`): its rows, its controls, its
 * place in a message list, and the change event that keeps it up to date.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

type Handler = (event: { payload: unknown }) => void;
const listeners = new Map<string, Handler[]>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: Handler) => {
    listeners.set(name, [...(listeners.get(name) ?? []), cb]);
    return () => {
      listeners.set(name, (listeners.get(name) ?? []).filter((h) => h !== cb));
    };
  }),
  emit: vi.fn(async () => {}),
}));

import { resetLogBufferForTest } from "../../logging";
import { resetDiscussionFocus } from "../../state/discussionFocus";
import { clearAllDiscussionSessions } from "../../state/discussionSession";
import { clearQuestionSets } from "../../state/questionSets";
import { otherCommand } from "../../test/invokeMocks";
import type { DelegatedTask, Delegation, Discussion, RemoteTask } from "../../types";
import { CLOSED_VIEW, DelegationCard } from "./DelegationCard";
import { DiscussionSurface } from "./DiscussionSurface";
import { placeDelegations } from "./useDelegationCards";

const task = (id: string, over: Partial<DelegatedTask> = {}): DelegatedTask => ({
  id,
  agent: "sec",
  title: `Task ${id}`,
  state: "queued",
  startedAt: null,
  endedAt: null,
  failure: null,
  toolCalls: [],
  result: null,
  ...over,
});

const record = (tasks: DelegatedTask[], over: Partial<Delegation> = {}): Delegation => ({
  id: "g1",
  discussionId: "d1",
  turnId: "t1",
  coordinator: "arch",
  createdAt: "2026-02-01T00:00:10Z",
  tasks,
  ...over,
});

/** What each delegation command answers, and the calls it got. */
let listed: Delegation[] = [];
let cancelFails = false;
let calls: [string, unknown][] = [];

beforeEach(() => {
  clearAllDiscussionSessions();
  clearQuestionSets();
  resetDiscussionFocus();
  resetLogBufferForTest();
  listeners.clear();
  listed = [];
  cancelFails = false;
  calls = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: unknown) => {
    if (cmd === "list_delegations") return Promise.resolve(listed);
    if (cmd === "cancel_delegated_task" || cmd === "cancel_delegation") {
      calls.push([cmd, args]);
      return cancelFails
        ? Promise.reject("delegation_not_found")
        : Promise.resolve(listed[0]);
    }
    if (cmd === "approve_remote_message" || cmd === "refuse_remote_message") {
      calls.push([cmd, args]);
      return Promise.resolve(listed[0]);
    }
    if (cmd === "browse_for_save_path") {
      return Promise.resolve({ selected: { path: "/home/me/report.pdf" } });
    }
    if (cmd === "save_remote_file") {
      calls.push([cmd, args]);
      return Promise.reject("write_failed");
    }
    return otherCommand(cmd);
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/** A card that holds its own view, as the surface does for it. */
function Card({ record }: { record: Delegation }) {
  const [view, setView] = useState(CLOSED_VIEW);
  return <DelegationCard record={record} view={view} onView={setView} />;
}

const rows = () => screen.getAllByTestId("delegation-row");
const states = () => screen.getAllByTestId("delegation-state").map((e) => e.textContent);
const times = () => screen.getAllByTestId("delegation-time").map((e) => e.textContent);

describe("DelegationCard", () => {
  it("DLC-FR-PBHT, DLC-FR-NILP: each row reads its agent, title, state word and elapsed time, and the header counts the working tasks", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-02-01T00:01:05Z"));
    render(
      <Card
        record={record([
          task("1", { state: "queued" }),
          task("2", { state: "working", startedAt: "2026-02-01T00:00:00Z" }),
          task("3", {
            state: "done",
            startedAt: "2026-02-01T00:00:00Z",
            endedAt: "2026-02-01T01:00:09Z",
          }),
          task("4", { state: "failed", failure: "timed_out" }),
          task("5", { state: "cancelled" }),
          task("6", { state: "interrupted", startedAt: "2026-02-01T00:00:00Z" }),
        ])}
      />,
    );
    expect(states()).toEqual([
      "Queued",
      "Working",
      "Done",
      "Failed",
      "Cancelled",
      "Interrupted",
    ]);
    expect(times()).toEqual(["", "1:05", "1:00:09", "", "", ""]);
    expect(rows()[1]).toHaveTextContent("@sec");
    expect(rows()[1]).toHaveTextContent("Task 2");
    expect(screen.getByTestId("delegation-card")).toHaveTextContent(
      "Delegated work · 1 working",
    );

    // A working row is updated in place.
    act(() => {
      vi.advanceTimersByTime(1000);
    });
    expect(times()[1]).toBe("1:06");
  });

  it("DLC-FR-AGNI, DLC-FR-VFWA: a row cancels its task, the header cancels all, and an ended task has no control", async () => {
    render(
      <Card
        record={record([task("1", { state: "working" }), task("2", { state: "done" })])}
      />,
    );
    expect(within(rows()[1]).queryByRole("button", { name: /^Cancel/ })).toBeNull();
    // A card with no open task has no cancel-all control.
    render(<Card record={record([task("3", { state: "failed" })], { id: "g2" })} />);
    expect(screen.getAllByRole("button", { name: "Cancel all" })).toHaveLength(1);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Cancel the delegated work “Task 1” of @sec" }));
      fireEvent.click(screen.getByRole("button", { name: "Cancel all" }));
    });
    expect(calls).toEqual([
      ["cancel_delegated_task", { delegationId: "g1", taskId: "1" }],
      ["cancel_delegation", { delegationId: "g1" }],
    ]);
  });

  it("DLC-FR-NIPA: a refused cancel shows an error and changes no row", async () => {
    cancelFails = true;
    render(<Card record={record([task("1", { state: "working" })])} />);
    fireEvent.click(screen.getByRole("button", { name: "Cancel all" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The delegated work could not be cancelled. Try again.",
    );
    expect(states()).toEqual(["Working"]);
  });

  it("DLC-FR-WRHX, DLC-FR-CWYC: a row opens to its failure, its tool calls and its result as plain text", () => {
    render(
      <Card
        record={record([
          task("1", {
            state: "done",
            toolCalls: [{ id: "c1", tool: "read_file", state: "done", keyInput: "docs/a.md" }],
            result: "**Gap** <img src=x>",
          }),
          task("2", { state: "failed", failure: "empty_reply" }),
        ])}
      />,
    );
    expect(screen.queryByTestId("tool-call-list")).toBeNull();
    const toggles = rows().map((row) => within(row).getByRole("button", { expanded: false }));
    fireEvent.click(toggles[0]);
    fireEvent.click(toggles[1]);
    expect(within(rows()[0]).getByTestId("tool-call-input")).toHaveTextContent("docs/a.md");
    const result = within(rows()[0]).getByTestId("delegation-result");
    expect(result.textContent).toBe("**Gap** <img src=x>");
    expect(result.querySelector("img")).toBeNull();
    expect(rows()[1]).toHaveTextContent("The sub-agent gave no result.");
    expect(rows()[1]).toHaveTextContent("No tool calls.");
  });
});

describe("DelegationCard: a remote task", () => {
  const remote = (over: Partial<RemoteTask> = {}): RemoteTask => ({
    addressId: "a1",
    agentKey: "gateway#report",
    agentName: "Reporter",
    destination: "https://gateway.example.com",
    messages: [
      {
        brief: "Make the **report**",
        files: [{ path: "docs/a.md", size: 2048 }],
        approval: "waiting",
        sentAt: null,
      },
    ],
    background: false,
    question: null,
    cause: null,
    detail: null,
    files: [],
    notKept: { tooLarge: 0, unreadable: 0, overLimit: 0 },
    ...over,
  });

  it("DLC-FR-HJNM, DLC-FR-PBHT: a waiting message shows in full without an opened row, and each answer goes to the backend", async () => {
    render(
      <Card
        record={record([
          task("1", { state: "awaiting_approval", remote: remote() }),
          task("2", { state: "input_required", remote: remote() }),
          task("3", { state: "refused", remote: remote() }),
        ])}
      />,
    );
    expect(states()).toEqual(["Waiting for approval", "Needs input", "Not sent"]);
    expect(rows()[0]).toHaveTextContent("Reporter");
    expect(rows()[0]).toHaveTextContent("Remote");
    // Only the task that waits for the author shows the message and the answers.
    const approval = screen.getByTestId("delegation-approval");
    expect(approval).toHaveTextContent("https://gateway.example.com");
    expect(approval).toHaveTextContent("docs/a.md2 KB");
    expect(screen.getByTestId("delegation-brief").textContent).toBe("Make the **report**");
    // A task that waits has not ended, so it can be cancelled.
    expect(within(rows()[1]).getByRole("button", { name: /^Cancel/ })).toBeInTheDocument();
    await act(async () => {
      fireEvent.click(within(approval).getByRole("button", { name: "Send" }));
    });
    await act(async () => {
      fireEvent.click(within(approval).getByRole("button", { name: "Do not send" }));
    });
    expect(calls).toEqual([
      ["approve_remote_message", { delegationId: "g1", taskId: "1" }],
      ["refuse_remote_message", { delegationId: "g1", taskId: "1" }],
    ]);
  });

  it("DLC-FR-QZEB, DLC-FR-MRAE, DLC-FR-CTVA, DLC-FR-XSFT: an open row shows what was sent and what came back, and saves a file at the selected place", async () => {
    const sent = remote().messages[0];
    render(
      <Card
        record={record([
          task("1", {
            state: "failed",
            remote: remote({
              background: true,
              messages: [{ ...sent, approval: "approved", sentAt: "2026-02-01T00:00:00Z" }],
              cause: "remote_failed",
              detail: "<b>quota</b>",
              question: "Which year?",
              notKept: { tooLarge: 1, unreadable: 0, overLimit: 2 },
              files: [
                {
                  id: "f1",
                  name: "report.pdf",
                  mediaType: "application/pdf",
                  size: null,
                  host: "files.example.com",
                },
              ],
            }),
          }),
        ])}
      />,
    );
    expect(rows()[0]).toHaveTextContent("Background");
    fireEvent.click(within(rows()[0]).getByRole("button", { expanded: false }));
    expect(rows()[0]).toHaveTextContent("The remote agent reported a failure.");
    expect(screen.getByTestId("delegation-cause-detail").textContent).toBe("<b>quota</b>");
    expect(screen.getByTestId("delegation-sent")).toHaveTextContent("Make the **report**");
    expect(screen.getByTestId("delegation-question")).toHaveTextContent("Which year?");
    expect(rows()[0]).toHaveTextContent("from files.example.com");
    expect(screen.getByTestId("delegation-not-kept")).toHaveTextContent(
      "Not kept: 1 file larger than 25 MB, 2 files over the limit of 20 files.",
    );

    fireEvent.click(screen.getByRole("button", { name: "Save the file report.pdf" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "“report.pdf” could not be saved. Try again.",
    );
    expect(calls).toEqual([
      [
        "save_remote_file",
        { delegationId: "g1", taskId: "1", fileId: "f1", destination: "/home/me/report.pdf" },
      ],
    ]);
  });
});

describe("DLC-FR-XHEC: the place of a card", () => {
  const at = (second: number) => ({ createdAt: `2026-02-01T00:00:${second}Z` });
  const comments = [at(10), at(20), at(30)];
  const created = (second: number) => record([], { createdAt: at(second).createdAt });

  it.each([
    ["before the first later comment", 15, 0, [[1, 1]], 0],
    ["after the last comment", 40, 0, [], 1],
    ["at the first comment that shows", 15, 2, [[2, 1]], 0],
  ] as const)("stands %s", (_name, second, visibleFrom, before, after) => {
    const placed = placeDelegations(comments, [created(second)], visibleFrom);
    expect([...placed.before].map(([index, list]) => [index, list.length])).toEqual(before);
    expect(placed.after).toHaveLength(after);
  });
});

describe("DLC-FR-MQMI: the cards of a discussion", () => {
  const discussion: Discussion = {
    id: "d1",
    target: { kind: "artifact", artifactId: "a.md" },
    fragmentTarget: null,
    comments: [
      {
        id: "c1",
        author: { kind: "human", login: "raver119" },
        body: "first",
        quotes: [],
        attachments: [],
        createdAt: "2026-02-01T00:00:00Z",
      },
    ],
    resolved: false,
    createdAt: "2026-02-01T00:00:00Z",
    updatedAt: "2026-02-01T00:00:00Z",
  };

  const emit = (payload: Delegation) =>
    act(() => {
      for (const handler of listeners.get("delegation-changed") ?? []) handler({ payload });
    });

  it("reads the records of the discussion and follows the change event", async () => {
    listed = [record([task("1", { state: "working" })])];
    const surface = (shown: Discussion) => (
      <DiscussionSurface
        discussion={shown}
        owner="rail"
        agents={[]}
        liveTurns={false}
        onReply={vi.fn(async () => undefined)}
        onSetResolved={vi.fn(async () => undefined)}
      />
    );
    const view = render(surface(discussion));
    await screen.findByTestId("delegation-card");
    expect(states()).toEqual(["Working"]);

    emit(record([task("1", { state: "done" })]));
    expect(states()).toEqual(["Done"]);
    // A record of another discussion draws no card.
    emit(record([task("9")], { id: "g2", discussionId: "d2" }));
    expect(screen.getAllByTestId("delegation-card")).toHaveLength(1);

    // DLC-FR-XHEC: a later comment stands after the card, and the card keeps
    // its open row when it moves.
    fireEvent.click(within(rows()[0]).getByRole("button", { expanded: false }));
    const reply = { ...discussion.comments[0], id: "c2", body: "merged answer" };
    view.rerender(
      surface({
        ...discussion,
        comments: [...discussion.comments, { ...reply, createdAt: "2026-02-01T00:00:20Z" }],
      }),
    );
    const card = screen.getByTestId("delegation-card");
    expect(
      card.compareDocumentPosition(screen.getByText("merged answer")) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(within(rows()[0]).getByRole("button", { expanded: true })).toBeInTheDocument();
  });
});
