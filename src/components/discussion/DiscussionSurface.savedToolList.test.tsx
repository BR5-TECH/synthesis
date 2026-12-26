/**
 * The saved activity row that follows a delivered answer
 * (`CTA-comment-agent-turns.md` CTA-FR-RFQB, CTA-FR-KDTM, CTA-FR-TGLS,
 * CTA-FR-GCKO, CTA-FR-MWPE; `CVP-conversation-presentation.md` CVP-FR-NMVH).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}));

import { resetLogBufferForTest } from "../../logging";
import { DiscussionSurface, type DiscussionSurfaceProps } from "./DiscussionSurface";
import { resetDiscussionFocus } from "../../state/discussionFocus";
import {
  clearAllDiscussionSessions,
  mergeDiscussionTurn,
  upsertDiscussionTurn,
} from "../../state/discussionSession";
import { clearQuestionSets } from "../../state/questionSets";
import type { AgentTurn, Comment, Discussion, SavedToolCall } from "../../types";
import { artifactDiscussionOrigin } from "../../test/origins";

beforeEach(() => {
  resetLogBufferForTest();
  clearAllDiscussionSessions();
  clearQuestionSets();
  resetDiscussionFocus();
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const saved: SavedToolCall[] = [
  { tool: "read_file", keyInput: "docs/spec.md", state: "done" },
  { tool: "openrouter:web_search", keyInput: "tauri 2 events", state: "failed", advisor: "sec" },
];

function agentComment(id: string, handle: string, toolCalls?: SavedToolCall[]): Comment {
  return {
    id,
    author: { kind: "agent", agentId: `agent-${handle}`, handle },
    body: `answer ${id}`,
    quotes: [],
    attachments: [],
    ...(toolCalls ? { toolCalls } : {}),
    createdAt: "2026-02-01T00:01:00Z",
  };
}

function discussion(...agents: Comment[]): Discussion {
  return {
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
      ...agents,
    ],
    resolved: false,
    createdAt: "2026-02-01T00:00:00Z",
    updatedAt: "2026-02-01T00:00:00Z",
  };
}

function turn(id: string, nickname: string, over: Partial<AgentTurn> = {}): AgentTurn {
  return {
    id,
    agentId: `agent-${nickname}`,
    nickname,
    origin: artifactDiscussionOrigin("d1", "a.md"),
    triggerCommentId: "c1",
    state: "running",
    failure: null,
    retryPermitted: false,
    startedAt: new Date(Date.UTC(2026, 1, 1, 0, 0, Number(id.slice(1)))).toISOString(),
    endedAt: null,
    activeToolCalls: [],
    imagesOmitted: false,
    toolCalls: [],
    deadlineStartedAt: null,
    deadlineAt: null,
    ...over,
  };
}

function surface(thread: Discussion, over: Partial<DiscussionSurfaceProps> = {}): React.ReactElement {
  return (
    <DiscussionSurface
      discussion={thread}
      owner="rail"
      agents={[]}
      liveTurns={false}
      onReply={vi.fn(async () => undefined)}
      onSetResolved={vi.fn(async () => undefined)}
      {...over}
    />
  );
}

describe("CTA-FR-RFQB, CTA-FR-KDTM: the saved row after its comment", () => {
  it("follows the comment, is collapsed, and expands to the saved calls with the advisor name", () => {
    render(surface(discussion(agentComment("c2", "arch", saved))));
    const row = screen.getByTestId("saved-activity-row");
    expect(row).toHaveTextContent("@arch called 2 tools");
    expect(row.previousElementSibling).toHaveAttribute("data-comment-id", "c2");
    const toggle = within(row).getByTestId("saved-activity-row-toggle");
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(within(row).queryByTestId("tool-call-list")).toBeNull();
    fireEvent.click(toggle);
    const entries = within(row).getAllByTestId("tool-call-entry");
    expect(entries).toHaveLength(2);
    expect(entries[0]).toHaveTextContent("read_file");
    expect(entries[0]).toHaveTextContent("docs/spec.md");
    expect(entries[0]).toHaveAttribute("data-state", "done");
    expect(within(entries[0]).queryByTestId("tool-call-advisor")).toBeNull();
    expect(within(entries[1]).getByTestId("tool-call-advisor")).toHaveTextContent("@sec");
    expect(entries[1]).toHaveAttribute("data-state", "failed");
  });

  it("CTA-FR-KDTM: each earlier answer keeps its own row, and a comment with no list has none", () => {
    render(
      surface(
        discussion(
          agentComment("c2", "arch", saved),
          agentComment("c3", "sec", [saved[0]]),
          agentComment("c4", "ops"),
          agentComment("c5", "ops", []),
        ),
      ),
    );
    const rows = screen.getAllByTestId("saved-activity-row");
    expect(rows.map((r) => r.textContent)).toEqual([
      "@arch called 2 tools",
      "@sec called 1 tool",
    ]);
    expect(rows.map((r) => r.getAttribute("data-comment-id"))).toEqual(["c2", "c3"]);
  });

  it("CTA-FR-KDTM: a relaunch shows the row collapsed again", () => {
    const thread = discussion(agentComment("c2", "arch", saved));
    const first = render(surface(thread));
    fireEvent.click(screen.getByTestId("saved-activity-row-toggle"));
    expect(screen.getByTestId("tool-call-list")).toBeInTheDocument();
    first.unmount();
    render(surface(thread));
    expect(screen.getByTestId("saved-activity-row-toggle")).toHaveAttribute(
      "aria-expanded",
      "false",
    );
  });

  it("CTA-FR-TGLS, CMT-FR-YWQD: the row has no author line, timestamp, Quote, cancel, or Retry", () => {
    render(surface(discussion(agentComment("c2", "arch", saved))));
    const row = screen.getByTestId("saved-activity-row");
    expect(row.querySelectorAll("button")).toHaveLength(1);
    expect(row.querySelector(".comment__head, .comment__time, .comment__author")).toBeNull();
    expect(within(row).queryByRole("button", { name: /quote|retry|cancel/i })).toBeNull();
    // The comment before it offers Quote; the row does not.
    expect(row.querySelector(".comment__quote-button")).toBeNull();
  });

  it("CTA-FR-MWPE: the draft column's stream variant renders the same row after the comment", () => {
    render(surface(discussion(agentComment("c2", "arch", saved)), { variant: "stream" }));
    const row = screen.getByTestId("saved-activity-row");
    expect(row).toHaveTextContent("@arch called 2 tools");
    expect(row.previousElementSibling?.closest("[data-comment-id]")?.getAttribute("data-comment-id")).toBe("c2");
    fireEvent.click(within(row).getByTestId("saved-activity-row-toggle"));
    expect(within(row).getAllByTestId("tool-call-entry")).toHaveLength(2);
  });
});

describe("CTA-FR-ZBIB, CTA-FR-GCKO, CTA-FR-KDTM: the saved row and the foot row", () => {
  it("a delivered turn leaves no foot row, so the same list never shows twice", () => {
    const calls = [{ id: "call-1", tool: "read_file", activationSeq: 1, state: "done" as const, keyInput: "x" }];
    const running = turn("t1", "arch", { toolCalls: calls });
    act(() => mergeDiscussionTurn("d1", running));
    render(surface(discussion()));
    act(() => mergeDiscussionTurn("d1", { ...running, state: "delivered", endedAt: "2026-02-01T00:01:00Z" }));
    expect(screen.queryByTestId("activity-row")).toBeNull();
  });

  it("CTA-FR-ZBIB, CTA-FR-KDTM: a turn that ended on a question leaves no foot row, because its question carries the list", () => {
    const calls = [{ id: "call-1", tool: "read_file", activationSeq: 1, state: "done" as const, keyInput: "x" }];
    const running = turn("t1", "arch", { toolCalls: calls });
    act(() => mergeDiscussionTurn("d1", running));
    render(surface(discussion(agentComment("c2", "arch", saved))));
    act(() =>
      mergeDiscussionTurn("d1", { ...running, state: "awaiting_reply", endedAt: "2026-02-01T00:01:00Z" }),
    );
    expect(screen.queryByTestId("activity-row")).toBeNull();
    expect(screen.getAllByTestId("saved-activity-row")).toHaveLength(1);
  });

  it("a turn that starts removes the foot rows and never a saved row", () => {
    const calls = [{ id: "call-1", tool: "read_file", activationSeq: 1, state: "done" as const, keyInput: "x" }];
    const first = turn("t1", "sec", { toolCalls: calls });
    act(() => mergeDiscussionTurn("d1", first));
    render(surface(discussion(agentComment("c2", "arch", saved))));
    act(() => mergeDiscussionTurn("d1", { ...first, state: "failed", endedAt: "2026-02-01T00:01:00Z" }));
    expect(screen.getAllByTestId("activity-row")).toHaveLength(1);
    expect(screen.getAllByTestId("saved-activity-row")).toHaveLength(1);
    act(() => upsertDiscussionTurn("d1", turn("t5", "ops")));
    expect(screen.queryByTestId("activity-row")).toBeNull();
    expect(screen.getAllByTestId("saved-activity-row")).toHaveLength(1);
  });
});

describe("PVC-FR-LGYT, PVC-FR-PXOE, PVC-FR-JBPC: a saved call with a legacy name", () => {
  const onTarget = (target: Discussion["target"], tool: string): Discussion => ({
    ...discussion(agentComment("c2", "arch", [{ tool, keyInput: null, state: "done" }])),
    target,
  });
  const shownTool = (): string => {
    fireEvent.click(screen.getByTestId("saved-activity-row-toggle"));
    return screen.getByTestId("tool-call-entry").querySelector(".tool-calls__name")!.textContent!;
  };
  const DRAFT = { kind: "draft", draftId: "dr1" } as const;
  const CHANGE = { kind: "change", streamId: "s1", change: "add-voice" } as const;

  for (const variant of ["card", "stream"] as const) {
    it(`${variant}: on a change target, saved read_draft shows read_change`, () => {
      render(surface(onTarget(DRAFT, "read_draft"), { variant }));
      expect(shownTool()).toBe("read_change");
    });

    it(`${variant}: on an OpenSpec change target, saved propose_change_edits shows propose_openspec_change_edits`, () => {
      render(surface(onTarget(CHANGE, "propose_change_edits"), { variant }));
      expect(shownTool()).toBe("propose_openspec_change_edits");
    });

    it(`${variant}: on a change target, saved propose_change_edits keeps its name`, () => {
      render(surface(onTarget(DRAFT, "propose_change_edits"), { variant }));
      expect(shownTool()).toBe("propose_change_edits");
    });
  }
});

const rounds = [
  {
    question: "What could break?",
    advisors: [
      {
        handle: "sec",
        title: "Security",
        state: "finished" as const,
        points: ["Keys rotate by hand"],
        questions: ["Who owns the keys?"],
      },
    ],
  },
];

describe("CTA-FR-QXXR, CVP-FR-HRGH: the advisors of a running Meta turn", () => {
  for (const variant of ["card", "stream"] as const) {
    it(`${variant}: the pending row shows what Meta asked and what the advisors said once they joined`, () => {
      render(surface(discussion(), { variant }));
      act(() => upsertDiscussionTurn("d1", turn("t1", "arch")));
      expect(screen.queryByTestId("advisors-list")).toBeNull();
      act(() => mergeDiscussionTurn("d1", turn("t1", "arch", { advisorRounds: rounds })));
      const toggle = screen.getByTestId("advisors-toggle");
      expect(toggle).toHaveTextContent("Advisors (1)");
      fireEvent.click(toggle);
      expect(screen.getByTestId("advisor-round-question")).toHaveTextContent("@arch asked");
      expect(screen.getByTestId("advisor-round-question")).toHaveTextContent("What could break?");
      expect(screen.getByTestId("advisor-role")).toHaveTextContent("Security");
      expect(screen.getByTestId("advisor-questions")).toHaveTextContent("Who owns the keys?");
    });
  }
});

describe("CTA-FR-RFQB, CMS-FR-TXRB: the first question of a submitted set", () => {
  function questionThread(): Discussion {
    const question: Comment = {
      ...agentComment("s1:01-1q", "arch", saved),
      body:
        "What should happen to the uploaded files?\n\n" +
        "1. Delete uploaded assets after failure\n" +
        "2. Keep them",
      attachments: [{ kind: "advisors", rounds }],
    };
    const answer: Comment = {
      id: "s1:01-2a",
      author: { kind: "human", login: "raver119" },
      body: "**Selected option:** Keep them",
      quotes: [],
      attachments: [],
      createdAt: "2026-02-01T00:02:00Z",
    };
    return discussion(question, answer);
  }

  for (const variant of ["card", "stream"] as const) {
    it(`${variant}: carries the Advisors list and the saved tool list of the turn that asked`, () => {
      render(surface(questionThread(), { variant }));
      // The draft column draws the exchange as one question card.
      if (variant === "stream") expect(screen.getByTestId("dds-question-card")).toBeInTheDocument();
      expect(screen.getByTestId("saved-activity-row")).toHaveTextContent("@arch called 2 tools");
      fireEvent.click(screen.getByTestId("advisors-toggle"));
      expect(screen.getByTestId("advisor-round-question")).toHaveTextContent("@arch asked");
    });
  }
});

describe("CVP-FR-HRGH: the Advisors list is never cut off", () => {
  for (const variant of ["card", "stream"] as const) {
    it(`${variant}: the list stands outside the capped attachment box`, () => {
      const answer: Comment = {
        ...agentComment("c2", "arch", saved),
        attachments: [
          { kind: "url", url: "https://example.com/a.png", mediaType: "image/png" },
          { kind: "advisors", rounds },
        ],
      };
      render(surface(discussion(answer), { variant }));
      expect(screen.getByTestId("comment-attachments")).toBeInTheDocument();
      expect(
        screen.getByTestId("advisors-list").closest('[data-testid="comment-attachments"]'),
      ).toBeNull();
    });
  }
});
