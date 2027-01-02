/**
 * The delegation card (`DLC-delegation-card.md`): its line, its rows, its
 * controls, its place in a message list, and the change event that keeps it up to date.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
import { artifactDiscussionOrigin } from "../../test/origins";
import type { AgentTurn, DelegatedTask, Delegation, Discussion, RemoteTask } from "../../types";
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
let answerFails = false;
let calls: [string, unknown][] = [];

beforeEach(() => {
  clearAllDiscussionSessions();
  clearQuestionSets();
  resetDiscussionFocus();
  resetLogBufferForTest();
  listeners.clear();
  listed = [];
  cancelFails = false;
  answerFails = false;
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
      return answerFails ? Promise.reject("delegation_not_found") : Promise.resolve(listed[0]);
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
const line = () => screen.getByTestId("delegation-summary");
const time = () => screen.getByTestId("delegation-time").textContent;
const openList = () => fireEvent.click(line());

describe("DelegationCard", () => {
  it("DLC-FR-IHFP, DLC-FR-SJXE, DLC-FR-BYLN, DLC-FR-UCPG: the card is one line with a mark for each task, and opens to the rows", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-02-01T00:01:05Z"));
    const { container } = render(
      <Card
        record={record([
          task("1", { state: "working", startedAt: "2026-02-01T00:00:15Z" }),
          task("2", {
            state: "done",
            startedAt: "2026-02-01T00:00:10Z",
            endedAt: "2026-02-01T00:00:40Z",
          }),
          task("3", { state: "failed", failure: "timed_out" }),
          task("4"),
        ])}
      />,
    );
    expect(line()).toHaveTextContent("4 agents, 1 works, 1 is queued, 1 is done, 1 failed");
    expect(line()).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryAllByTestId("delegation-row")).toHaveLength(0);
    const marks = [...container.querySelectorAll<HTMLElement>(".delegation__marks .dash-mark")];
    expect(marks.map((mark) => mark.dataset.kind)).toEqual(["agent", "merged", "failed", "waits"]);

    openList();
    expect(states()).toEqual(["Working 0:50", "Done in 0:30", "Failed", "Queued"]);
    expect(rows()[0]).toHaveTextContent("@sec Task 1");
    // DLC-FR-OVHD, DLC-FR-NILP: the line and a working row count in place.
    expect(time()).toBe("0:55");
    act(() => {
      vi.advanceTimersByTime(1000);
    });
    expect(time()).toBe("0:56");
    expect(states()[0]).toBe("Working 0:51");
    openList();
    expect(screen.queryAllByTestId("delegation-row")).toHaveLength(0);
  });

  it("DLC-FR-VFWA: a row cancels its task, the open line cancels all, and an ended task has no control", async () => {
    render(
      <Card
        record={record([task("1", { state: "working" }), task("2", { state: "done" })])}
      />,
    );
    expect(screen.queryByRole("button", { name: "Cancel all" })).toBeNull();
    openList();
    expect(within(rows()[1]).queryByRole("button", { name: /^Cancel/ })).toBeNull();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Cancel the delegated work “Task 1” of @sec" }));
    });
    // The control goes away with the answer, so the focus goes to the row.
    expect(within(rows()[0]).getByRole("button", { expanded: false })).toHaveFocus();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Cancel all" }));
    });
    expect(calls).toEqual([
      ["cancel_delegated_task", { delegationId: "g1", taskId: "1" }],
      ["cancel_delegation", { delegationId: "g1" }],
    ]);
    expect(line()).toHaveFocus();
  });

  it("DLC-FR-NIPA: a refused cancel shows an error and changes no row", async () => {
    cancelFails = true;
    render(<Card record={record([task("1", { state: "working" })])} />);
    openList();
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
    openList();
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

  it("DLC-FR-HJNM, DLC-FR-BYLN: a waiting message opens the list, shows in full also in a closed list, and each answer goes to the backend", async () => {
    render(
      <Card
        record={record([
          task("1", { state: "awaiting_approval", remote: remote() }),
          task("2", { state: "input_required", remote: remote({ question: `Which\n${"year ".repeat(60)}` }) }),
        ])}
      />,
    );
    expect(line()).toHaveTextContent("2 remote agents, 1 needs you, 1 needs input");
    expect(line()).toHaveAttribute("aria-expanded", "true");
    // DLC-FR-VFWA: Cancel all is for work that is queued or working.
    expect(screen.queryByRole("button", { name: "Cancel all" })).toBeNull();
    expect(rows()[0]).toHaveTextContent("Reporter");
    expect(rows()[0]).toHaveTextContent("Remote");
    // DLC-FR-QZEB: the row has the start of the question, in one line.
    expect(screen.getByTestId("delegation-asks").textContent).toMatch(/^\. It asks: “Which year year .*…”$/);
    // DLC-FR-VFWA: a task that waits has not ended, so it can be cancelled.
    expect(within(rows()[1]).getByRole("button", { name: /^Cancel/ })).toBeInTheDocument();

    openList();
    expect(line()).toHaveAttribute("aria-expanded", "false");
    expect(states()).toEqual(["Waiting for approval"]);
    const approval = screen.getByTestId("delegation-approval");
    expect(approval).toHaveTextContent("https://gateway.example.com");
    expect(approval).toHaveTextContent("docs/a.md2 KB");
    expect(within(approval).getByText("Make the **report**")).toBeInTheDocument();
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

  it("DLC-FR-HJNM: a refused answer shows an error, and the author can answer again", async () => {
    answerFails = true;
    render(<Card record={record([task("1", { state: "awaiting_approval", remote: remote() })])} />);
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Your answer could not be recorded. Try again.",
    );
    await waitFor(() => expect(screen.getByRole("button", { name: "Send" })).toBeEnabled());
  });

  it("DLC-FR-BYLN: the list stays open after the author answers", async () => {
    const waiting = record([task("1", { state: "awaiting_approval", remote: remote() })]);
    const view = render(<Card record={waiting} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Send" }));
    });
    expect(within(rows()[0]).getByRole("button", { expanded: false })).toHaveFocus();
    const asks = task("1", { state: "input_required", remote: remote({ question: "Which year?" }) });
    view.rerender(<Card record={record([asks])} />);
    expect(states()).toEqual(["Needs input"]);
    expect(screen.getByTestId("delegation-asks").textContent).toBe(". It asks: “Which year?”");
  });

  it("DLC-FR-QZEB, DLC-FR-MRAE, DLC-FR-CTVA, DLC-FR-XSFT: a row shows and saves the files that came back, and opens to what was sent", async () => {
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
    openList();
    expect(rows()[0]).toHaveTextContent("Background");
    expect(rows()[0]).toHaveTextContent("from files.example.com");
    expect(screen.getByRole("button", { name: "Save the file report.pdf" })).toBeInTheDocument();
    expect(screen.getByTestId("delegation-not-kept")).toHaveTextContent(
      "Not kept: 1 file larger than 25 MB, 2 files over the limit of 20 files.",
    );
    fireEvent.click(within(rows()[0]).getByRole("button", { expanded: false }));
    expect(rows()[0]).toHaveTextContent("The remote agent reported a failure.");
    expect(screen.getByTestId("delegation-cause-detail").textContent).toBe("<b>quota</b>");
    expect(screen.getByTestId("delegation-sent")).toHaveTextContent("Make the **report**");
    expect(screen.getByTestId("delegation-question")).toHaveTextContent("Which year?");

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

  // DLC-FR-WQTB: a turn with no pending contribution leaves the card in the place of its time.
  it.each([
    ["of the turn of the record", "t1", 0, 1],
    ["of another turn", "t2", 1, 0],
  ])("DLC-FR-WQTB: looks at the pending contribution %s", (_name, pending, after, byTurn) => {
    const placed = placeDelegations(comments, [created(40)], 0, [pending]);
    expect([placed.after.length, placed.byTurn.get("t1")?.length ?? 0]).toEqual([after, byTurn]);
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
    openList();
    expect(states()).toEqual(["Working"]);

    emit(record([task("1", { state: "done" })]));
    expect(states()).toEqual(["Done"]);
    // A record of another discussion draws no card.
    emit(record([task("9")], { id: "g2", discussionId: "d2" }));
    expect(screen.getAllByTestId("delegation-card")).toHaveLength(1);

    // DLC-FR-XHEC: a later comment stands after the card, and the card keeps
    // its open list and row when it moves.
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

  it.each([
    ["the card variant", undefined, "comment-pending"],
    ["the stream", "stream", "dds-transient"],
  ] as const)("DLC-FR-WQTB: in %s, the card stands after the pending contribution of its turn and outside its live region", async (_name, variant, testId) => {
    listed = [record([task("1", { state: "working" })])];
    const turn = {
      id: "t1",
      agentId: "agent-arch",
      nickname: "arch",
      origin: artifactDiscussionOrigin("d1", "a.md"),
      state: "running",
      startedAt: "2026-02-01T00:00:05Z",
      endedAt: null,
      activeToolCalls: [],
    } as unknown as AgentTurn;
    render(
      <DiscussionSurface
        discussion={discussion}
        owner="rail"
        variant={variant}
        agents={[]}
        liveTurns={false}
        pendingTurns={[turn]}
        onReply={vi.fn(async () => undefined)}
        onSetResolved={vi.fn(async () => undefined)}
      />,
    );
    const card = await screen.findByTestId("delegation-card");
    expect(screen.getByTestId(testId).nextElementSibling).toBe(card);
  });
});
