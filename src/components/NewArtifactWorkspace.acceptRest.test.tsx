/**
 * Accept the rest after the author rejected some changes
 * (`../../specifications/ui/DCR-draft-change-review.md` DCR-FR-CXZG).
 *
 * Driven through the whole tab: the author rejects a change with its chip, and
 * Accept the rest then names only the changes still undecided. The rejected
 * change stays rejected, and the batch that leaves nothing undecided resolves
 * the proposal.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

/**
 * DCR-FR-12: the change's actions, as a stand-in for the chip. jsdom renders
 * no box, so the real chip never shows here. The stand-in calls the same
 * handlers that the real chip calls.
 */
vi.mock("./Editor/ReviewOverlay", async () => {
  const { createElement } = await import("react");
  type Review = import("./Editor/props").EditorReview;
  return {
    ReviewOverlay: ({ review }: { review: Review | undefined }) => {
      if (review === undefined || review.focused === null) return null;
      const id = review.focused;
      return createElement(
        "div",
        { role: "group", "aria-label": "Actions for the change under review" },
        createElement(
          "button",
          { type: "button", disabled: review.busy, onClick: () => review.onReject(id) },
          "Reject",
        ),
      );
    },
  };
});

import {
  PROMPT,
  draft,
  freshHistory,
  makeStubs,
  renderWorkspace,
} from "../test/newArtifactFixtures";
import { hunkCandidateBuffers } from "../state/candidateBuffers";
import { resetDraftProposals } from "../state/draftProposals";
import { resetDraftDiscussions, setFocusedHunk } from "../state/draftDiscussion";
import { resetProposalHunks } from "../state/proposalHunks";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetDiscussionFocus } from "../state/discussionFocus";
import { resetLogBufferForTest } from "../logging";

const { stub } = makeStubs(invokeMock);

const callsTo = (cmd: string) =>
  invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

const BODY = "# Spec\n\nThe first line.\n\nThe second line.\n\nThe third line.\n";
const AGENT = { kind: "agent", agentId: "a1", handle: "arch", model: "m" };

function row(id: string, state = "pending") {
  return { id, kind: "replace", state, edited: false, revision: 0 };
}

function proposal(states: [string, string, string], state = "pending") {
  const count = (s: string) => states.filter((x) => x === s).length;
  return {
    id: "p1",
    draftId: "d1",
    path: PROMPT,
    agent: AGENT,
    rationale: "Three things to tighten.",
    threadId: "t1",
    commentId: "c1",
    state,
    candidateEdited: false,
    legacy: false,
    hunkCount: 3,
    counts: {
      pending: count("pending"),
      accepted: count("accepted"),
      rejected: count("rejected"),
      discussing: 0,
      withdrawn: 0,
    },
    ledger: states.map((s, at) => row(`h${at + 1}`, s)),
    createdAt: "2026-01-01T00:00:00Z",
  };
}

function hunk(id: string, before: string, after: string) {
  const at = BODY.indexOf(before);
  return {
    id,
    kind: "replace",
    revision: 0,
    before,
    after,
    anchor: { lead: "", trail: "", hint_start: at, hint_end: at + before.length },
  };
}

const HUNKS = {
  hunks: [
    hunk("h1", "The first line.", "The opening line."),
    hunk("h2", "The second line.", "The middle line."),
    hunk("h3", "The third line.", "The closing line."),
  ],
  resolutions: [
    { kind: "resolved", start: 0, end: 1 },
    { kind: "resolved", start: 2, end: 3 },
    { kind: "resolved", start: 4, end: 5 },
  ],
  checksum: "hc-1",
  legacy: false,
};

/** The backend: a reject moves the record, and a batch settles the rest. */
function backend() {
  const fallback = invokeMock.getMockImplementation();
  const held = { record: proposal(["pending", "pending", "pending"]) };
  // The list read after a decision answers what the backend now holds.
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    switch (cmd) {
      case "open_draft":
        return draft();
      case "list_draft_history":
        return freshHistory();
      case "load_draft_file_contents":
        return { body: BODY, checksum: "c1" };
      case "list_draft_change_proposals":
        return [held.record];
      case "load_draft_change_proposal_hunks":
        return HUNKS;
      case "reject_draft_change_hunk": {
        const states = held.record.ledger.map((r) =>
          r.id === args?.hunkId ? "rejected" : r.state,
        ) as [string, string, string];
        held.record = proposal(states);
        return { proposal: held.record, originKind: "draft_discussion" };
      }
      case "accept_draft_change_hunks": {
        const named = (args?.hunkIds ?? []) as string[];
        const states = held.record.ledger.map((r) =>
          named.includes(r.id) ? "accepted" : r.state,
        ) as [string, string, string];
        const undecided = states.some((s) => s === "pending");
        held.record = proposal(states, undecided ? "pending" : "accepted");
        return {
          proposal: held.record,
          commentId: undecided ? undefined : "decision-1",
          originKind: "draft_discussion",
        };
      }
      default:
        return fallback ? fallback(cmd, args) : Promise.reject(new Error(cmd));
    }
  });
  return held;
}

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  hunkCandidateBuffers.clear();
  clearAllDiscussionSessions();
  resetDiscussionFocus();
  resetDraftProposals();
  resetDraftDiscussions();
  resetProposalHunks();
  stub();
});

afterEach(cleanup);

describe("Accept the rest after a rejection (DCR-FR-CXZG)", () => {
  it("DCR-FR-CXZG, DCR-FR-14, DCP-FR-DRYI: a change the author just rejected is not named, even before the event of the rejection, and the rest resolve the proposal", async () => {
    backend();
    renderWorkspace();
    const bar = await screen.findByRole("region", { name: "Proposed edits" });
    await waitFor(() => expect(callsTo("load_draft_change_proposal_hunks").length).toBeGreaterThan(0));

    // The author rejects the second change with its chip.
    act(() => setFocusedHunk("d1", "h2"));
    const chip = await screen.findByRole("group", { name: "Actions for the change under review" });
    await userEvent.click(within(chip).getByRole("button", { name: "Reject" }));
    await waitFor(() =>
      expect(callsTo("reject_draft_change_hunk")).toEqual([
        { proposalId: "p1", hunkId: "h2", feedback: null },
      ]),
    );

    // At once, with no event of the rejection delivered: the decision's own
    // answer is what the review knows.
    const acceptRest = within(bar).getByRole("button", { name: "Accept the rest" });
    await waitFor(() => expect(acceptRest).toBeEnabled());
    await userEvent.click(acceptRest);

    // DCR-FR-CXZG: one call, with the undecided changes alone.
    await waitFor(() =>
      expect(callsTo("accept_draft_change_hunks")).toEqual([
        { proposalId: "p1", hunkIds: ["h1", "h3"], feedback: null },
      ]),
    );
    expect(callsTo("accept_draft_change_hunk")).toHaveLength(0);
    expect(screen.queryByRole("alert")).toBeNull();
    // The batch resolved the proposal, so the review of it ends.
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Proposed edits" })).toBeNull(),
    );
  });
});
