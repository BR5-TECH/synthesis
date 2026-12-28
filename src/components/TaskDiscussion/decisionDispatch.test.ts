import { beforeEach, describe, expect, it, vi } from "vitest";

const dispatchAgentTurn = vi.fn();
const dispatchAgentGroup = vi.fn();
const loadAgentGroupSettings = vi.fn();
const listProjectAgents = vi.fn();
const readDiscussion = vi.fn();
vi.mock("../../api", () => ({
  dispatchAgentTurn: (a: unknown) => dispatchAgentTurn(a),
  dispatchAgentGroup: (a: unknown) => dispatchAgentGroup(a),
  loadAgentGroupSettings: () => loadAgentGroupSettings(),
  listProjectAgents: () => listProjectAgents(),
  readDiscussion: (id: string) => readDiscussion(id),
}));
const logWarn = vi.fn();
vi.mock("../../logging", () => ({
  logInfo: vi.fn(),
  logWarn: (...a: unknown[]) => logWarn(...a),
  logDebug: vi.fn(),
}));

import { dispatchDecision } from "./decisionDispatch";
import { refreshAgentGroupSwitch, resetAgentGroupSwitch } from "../../state/agentGroupSwitch";
import { clearConversationThreads } from "../../state/conversationThreads";
import {
  clearAllDiscussionSessions,
  getDiscussionSession,
} from "../../state/discussionSession";
import type {
  Comment,
  DecisionOutcome,
  Discussion,
  TaskChangeProposal,
  Participant,
  ProjectAgent,
} from "../../types";
import { taskDiscussionOrigin, expectBackendOrigin } from "../../test/origins";

const human: Participant = { kind: "human", login: "raver119" };

function comment(id: string, body: string): Comment {
  return { id, author: human, body, quotes: [], attachments: [], createdAt: "2026-09-10T12:00:00Z" };
}

const fragment = {
  owner: { kind: "draft", draftId: "d1" },
  path: "prompt.md",
  start: 2,
  end: 9,
  quote: "passage",
} as const;

function thread(over: Partial<Discussion> = {}): Discussion {
  return {
    id: "t1",
    target: { kind: "draft", draftId: "d1" },
    fragmentTarget: null,
    comments: [comment("c0", "@arch thoughts?"), comment("decision-1", "Accepted.")],
    resolved: false,
    createdAt: "2026-09-10T11:00:00Z",
    updatedAt: "2026-09-10T12:00:00Z",
    ...over,
  };
}

const proposal = { id: "p1", draftId: "d1", threadId: "t1" } as TaskChangeProposal;
const outcome = { proposal, commentId: "decision-1", originKind: "draft_discussion" } as DecisionOutcome;
const roster: ProjectAgent[] = [
  {
    agent: { id: "arch", nickname: "arch", model: "m", title: "t", instructions: "" },
    availability: "ready",
  } as unknown as ProjectAgent,
];

beforeEach(() => {
  dispatchAgentTurn.mockReset().mockImplementation(({ origin }: { origin: unknown }) => {
    expectBackendOrigin(origin);
    return Promise.resolve(undefined);
  });
  listProjectAgents.mockReset().mockResolvedValue(roster);
  readDiscussion.mockReset();
  logWarn.mockReset();
  clearConversationThreads();
  clearAllDiscussionSessions();
  resetAgentGroupSwitch();
  dispatchAgentGroup.mockReset();
  loadAgentGroupSettings.mockReset().mockResolvedValue({ enabled: false, joinTimeoutSecs: 60 });
});

describe("telling the conversation what was decided (DCR-FR-15)", () => {
  it("FDS-FR-IWBN: an act on a panel of the Factory reaches its agent, and nobody where the thread did not read", async () => {
    const target = { kind: "factory", surface: "floor", subject: null } as const;
    const panel = { id: "s1", threadId: "t1", target, askedBy: "arch" };
    readDiscussion.mockRejectedValueOnce(new Error("no link"));
    const old = thread({ target, comments: [comment("c0", "@arch thoughts?")] });
    await dispatchDecision(panel, outcome, old, roster, "");
    // The backend can answer this act already.
    expect(dispatchAgentTurn).not.toHaveBeenCalled();
    readDiscussion.mockResolvedValue(thread({ target }));
    await dispatchDecision(panel, outcome, old, roster, "");
    expect(dispatchAgentTurn).toHaveBeenCalledTimes(1);
    expect(dispatchAgentTurn.mock.calls[0][0]).toMatchObject({ nickname: "arch" });
  });

  it("CTA-FR-UGBA, DCR-FR-15: with the agent group switch on, a decision is one group dispatch", async () => {
    loadAgentGroupSettings.mockResolvedValue({ enabled: true, joinTimeoutSecs: 60 });
    await refreshAgentGroupSwitch();
    dispatchAgentGroup.mockResolvedValue({
      mode: "advisor",
      groupId: "g1",
      driver: null,
      turns: [],
      refusals: [],
    });
    readDiscussion.mockResolvedValue(thread());

    await dispatchDecision(proposal, outcome, undefined, roster, "");

    expect(dispatchAgentTurn).not.toHaveBeenCalled();
    expect(dispatchAgentGroup).toHaveBeenCalledTimes(1);
    expect(dispatchAgentGroup.mock.calls[0][0]).toEqual({
      nicknames: ["arch"],
      origin: taskDiscussionOrigin("t1", "d1"),
      triggerCommentId: "decision-1",
    });
  });

  it("CTA-FR-UGBA: a refused group dispatch is logged by its typed code and the nickname", async () => {
    loadAgentGroupSettings.mockResolvedValue({ enabled: true, joinTimeoutSecs: 60 });
    await refreshAgentGroupSwitch();
    dispatchAgentGroup.mockRejectedValue("agent_unavailable");
    readDiscussion.mockResolvedValue(thread());

    await dispatchDecision(proposal, outcome, undefined, roster, "");

    await vi.waitFor(() => expect(logWarn).toHaveBeenCalled());
    expect(logWarn.mock.calls[0][2]).toMatchObject({ proposalId: "p1", nickname: "arch" });
  });

  it("DCR-FR-15, AGC-FR-05: a whole-task discussion dispatches with the origin the backend reads", async () => {
    readDiscussion.mockResolvedValue(thread());

    await dispatchDecision(proposal, outcome, undefined, roster, "");

    expect(dispatchAgentTurn).toHaveBeenCalledTimes(1);
    expect(dispatchAgentTurn.mock.calls[0][0]).toEqual({
      nickname: "arch",
      origin: taskDiscussionOrigin("t1", "d1"),
      triggerCommentId: "decision-1",
    });
  });

  it("DCR-FR-15, AGC-FR-05: a fragment discussion sends its own fragment target", async () => {
    readDiscussion.mockResolvedValue(thread({ fragmentTarget: fragment }));

    await dispatchDecision(proposal, outcome, undefined, roster, "");

    expect(dispatchAgentTurn.mock.calls[0][0].origin).toEqual({
      discussionId: "t1",
      target: { kind: "draft", draftId: "d1" },
      fragmentTarget: fragment,
    });
  });

  it("DCR-FR-15, AGC-FR-05: a conversation that could not be read still sends an origin the backend reads", async () => {
    readDiscussion.mockRejectedValue("comment_thread_not_found");

    // The feedback names the agent, so the decision reaches it without the thread.
    await dispatchDecision(proposal, outcome, undefined, roster, "@arch see this");

    expect(dispatchAgentTurn).toHaveBeenCalledTimes(1);
    expect(dispatchAgentTurn.mock.calls[0][0].origin).toEqual(
      taskDiscussionOrigin("t1", "d1"),
    );
  });

  it("PCR-FR-14, DCR-FR-15: a refused dispatch is logged by its typed code and not surfaced", async () => {
    readDiscussion.mockResolvedValue(thread());
    dispatchAgentTurn.mockRejectedValue(
      new Error('invalid args `origin`: unknown variant "a private passage"'),
    );

    await dispatchDecision(proposal, outcome, undefined, roster, "");

    await vi.waitFor(() => expect(logWarn).toHaveBeenCalledTimes(1));
    expect(logWarn.mock.calls[0][2]).toEqual({
      proposalId: "p1",
      nickname: "arch",
      failure: "unexpected",
    });
    expect(JSON.stringify(logWarn.mock.calls[0])).not.toContain("a private passage");
    expect(getDiscussionSession("t1").turnFailure).toBeUndefined();
  });
});
