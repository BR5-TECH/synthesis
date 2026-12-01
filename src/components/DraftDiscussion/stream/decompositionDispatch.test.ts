import { beforeEach, describe, expect, it, vi } from "vitest";

const dispatchAgentTurn = vi.fn();
const dispatchAgentGroup = vi.fn();
const loadAgentGroupSettings = vi.fn();
const listProjectAgents = vi.fn();
const readDiscussion = vi.fn();
vi.mock("../../../api", () => ({
  dispatchAgentTurn: (a: unknown) => dispatchAgentTurn(a),
  dispatchAgentGroup: (a: unknown) => dispatchAgentGroup(a),
  loadAgentGroupSettings: () => loadAgentGroupSettings(),
  listProjectAgents: () => listProjectAgents(),
  readDiscussion: (id: string) => readDiscussion(id),
}));
vi.mock("../../../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
}));

import { askForNextDraft } from "./decompositionDispatch";
import { refreshAgentGroupSwitch, resetAgentGroupSwitch } from "../../../state/agentGroupSwitch";
import { clearConversationThreads } from "../../../state/conversationThreads";
import type { Comment, Discussion, NewDraftProposal, Participant } from "../../../types";
import { draftDiscussionOrigin } from "../../../test/origins";

const human: Participant = { kind: "human", login: "raver119" };
const arch: Participant = { kind: "agent", agentId: "arch", handle: "arch" };

function comment(id: string, author: Participant, body: string): Comment {
  return { id, author, body, quotes: [], attachments: [], createdAt: "2026-09-10T12:00:00Z" };
}

function thread(): Discussion {
  return {
    id: "t1",
    target: { kind: "draft", draftId: "d1" },
    fragmentTarget: null,
    comments: [
      comment("c0", human, "@arch split it"),
      comment("c1", arch, "Here is the first part."),
      comment("decision-1", human, "Accepted."),
    ],
    resolved: false,
    createdAt: "2026-09-10T11:00:00Z",
    updatedAt: "2026-09-10T12:00:00Z",
  };
}

const newest = {
  id: "n1",
  threadId: "t1",
  draftId: "d1",
  agent: arch,
} as unknown as NewDraftProposal;

const roster = [
  {
    agent: { id: "arch", nickname: "arch", model: "m", title: "t", instructions: "" },
    availability: "ready",
  },
];

beforeEach(() => {
  dispatchAgentTurn.mockReset().mockResolvedValue(undefined);
  dispatchAgentGroup
    .mockReset()
    .mockResolvedValue({ mode: "advisor", groupId: "g1", driver: null, turns: [], refusals: [] });
  loadAgentGroupSettings.mockReset().mockResolvedValue({ enabled: false, joinTimeoutSecs: 60 });
  listProjectAgents.mockReset().mockResolvedValue(roster);
  readDiscussion.mockReset().mockResolvedValue(thread());
  resetAgentGroupSwitch();
  clearConversationThreads();
});

describe("Ask for next draft (DCR-FR-UVMY)", () => {
  it("DCR-FR-UVMY, CTA-FR-RPVU: with the switch off, one turn per agent, with the newest decision as the trigger", async () => {
    expect(await askForNextDraft(newest)).toBe(1);
    expect(dispatchAgentGroup).not.toHaveBeenCalled();
    expect(dispatchAgentTurn).toHaveBeenCalledWith({
      nickname: "arch",
      origin: draftDiscussionOrigin("t1", "d1"),
      triggerCommentId: "decision-1",
    });
  });

  it("DCR-FR-UVMY, CTA-FR-UGBA: with the switch on, one group dispatch for the same agents and trigger", async () => {
    loadAgentGroupSettings.mockResolvedValue({ enabled: true, joinTimeoutSecs: 60 });
    await refreshAgentGroupSwitch();

    expect(await askForNextDraft(newest)).toBe(1);
    expect(dispatchAgentTurn).not.toHaveBeenCalled();
    expect(dispatchAgentGroup).toHaveBeenCalledWith({
      nicknames: ["arch"],
      origin: draftDiscussionOrigin("t1", "d1"),
      triggerCommentId: "decision-1",
    });
  });
});
