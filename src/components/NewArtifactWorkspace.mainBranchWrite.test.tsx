/**
 * The writes of the New Artifact workspace that ask for the confirmation on a
 * main branch (`../../specifications/ui/MBW-main-branch-write.md` MBW-FR-DBGA,
 * MBW-FR-XBJS, MBW-FR-ILFN): the accept of a change of the draft's proposal,
 * Accept the rest of its changes (`DCR-draft-change-review.md` DCR-FR-CXZG), and the
 * rename of the draft from the title of its tab.
 */
import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

/**
 * DCR-FR-12: the Accept of the chip, as a stand-in for the chip. jsdom renders
 * no box to place the real chip from, so it never shows here. The stand-in
 * calls the same handler as the real chip.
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
          { type: "button", disabled: review.busy, onClick: () => review.onAccept(id) },
          "Accept",
        ),
      );
    },
  };
});

import { PROMPT, draft, freshHistory, makeStubs, renderWorkspace } from "../test/newArtifactFixtures";
import { MainBranchWriteHost } from "./MainBranchWrite";
import { otherCommand } from "../test/invokeMocks";
import { mainGuard, scriptedReads } from "../test/mainBranchWriteFixtures";
import { currentMainBranchWrite } from "../state/mainBranchWrite";
import { hunkCandidateBuffers } from "../state/candidateBuffers";
import { resetDraftProposals } from "../state/draftProposals";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { resetProposalHunks } from "../state/proposalHunks";
import { clearAllDiscussionSessions } from "../state/discussionSession";
import { resetDiscussionFocus } from "../state/discussionFocus";
import { resetLogBufferForTest } from "../logging";

const { stub } = makeStubs(invokeMock);

const callsTo = (cmd: string) =>
  invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

const BODY = "# Spec\n\nThe first line.\n\nThe second line.\n";

const PROPOSAL = {
  id: "p1",
  draftId: "d1",
  path: PROMPT,
  agent: { kind: "agent", agentId: "a1", handle: "arch", model: "m" },
  rationale: "Two things to tighten.",
  threadId: "t1",
  commentId: "c1",
  state: "pending",
  candidateEdited: false,
  legacy: false,
  hunkCount: 2,
  counts: { pending: 2, accepted: 0, rejected: 0, discussing: 0 },
  ledger: [
    { id: "h1", kind: "replace", state: "pending", edited: false, revision: 0 },
    { id: "h2", kind: "replace", state: "pending", edited: false, revision: 0 },
  ],
  createdAt: "2026-01-01T00:00:00Z",
};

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
    hunk("h2", "The second line.", "The closing line."),
  ],
  resolutions: [
    { kind: "resolved", start: 0, end: 1 },
    { kind: "resolved", start: 2, end: 3 },
  ],
  checksum: "hc-1",
  legacy: false,
};

function proposalBackend() {
  invokeMock.mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "open_draft":
        return draft();
      case "list_draft_history":
        return freshHistory();
      case "load_draft_file_contents":
        return { body: BODY, checksum: "c1" };
      case "save_draft_file_contents":
        return { checksum: "c2" };
      case "list_draft_change_proposals":
        return [PROPOSAL];
      case "load_draft_change_proposal_hunks":
        return HUNKS;
      case "accept_draft_change_hunk":
      case "accept_draft_change_hunks":
        return { proposal: PROPOSAL, commentId: undefined, originKind: "draft_discussion" };
      default:
        return otherCommand(cmd);
    }
  });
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

describe("the writes of the draft workspace on a main branch (MBW-FR-DBGA)", () => {
  it("DCR-FR-13, MBW-FR-DBGA, MBW-FR-XBJS: Accept waits for the confirmation, a cancel invokes no accept, and a confirm invokes it once", async () => {
    const reads = scriptedReads(mainGuard());
    proposalBackend();
    renderWorkspace();
    render(<MainBranchWriteHost />);
    await screen.findByRole("region", { name: "Proposed edits" });
    await waitFor(() => expect(callsTo("load_draft_change_proposal_hunks")).toHaveLength(1));
    // DCR-FR-13: the Accept of the chip decides the change under review alone.
    // A cancelled decision ends after its confirmation closes, so the test
    // waits until Accept is on again.
    const accept = async () => {
      const chip = await screen.findByRole("group", { name: "Actions for the change under review" });
      const button = within(chip).getByRole("button", { name: "Accept" });
      await waitFor(() => expect(button).toBeEnabled());
      await userEvent.click(button);
    };

    await accept();
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("You asked to accept a change.");
    expect(callsTo("accept_draft_change_hunk")).toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(currentMainBranchWrite()).toBeNull());
    expect(callsTo("accept_draft_change_hunk")).toHaveLength(0);
    expect(reads.confirms).toEqual([]);

    await accept();
    await userEvent.click(await screen.findByRole("button", { name: "Confirm write to main" }));
    await waitFor(() => expect(callsTo("accept_draft_change_hunk")).toHaveLength(1));
    expect(callsTo("accept_draft_change_hunk")[0]).toEqual({
      proposalId: "p1",
      hunkId: "h1",
      feedback: null,
    });
    expect(reads.confirms).toEqual(["main"]);
  });

  it("DCR-FR-CXZG, MBW-FR-DBGA, MBW-FR-XBJS: Accept the rest asks for the confirmation once for the whole batch, a cancel invokes no accept, and a confirm invokes the batch once", async () => {
    const reads = scriptedReads(mainGuard());
    proposalBackend();
    renderWorkspace();
    render(<MainBranchWriteHost />);
    const bar = await screen.findByRole("region", { name: "Proposed edits" });
    await waitFor(() => expect(callsTo("load_draft_change_proposal_hunks")).toHaveLength(1));

    await userEvent.click(within(bar).getByRole("button", { name: "Accept the rest" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("You asked to accept a change.");
    expect(callsTo("accept_draft_change_hunks")).toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(currentMainBranchWrite()).toBeNull());
    expect(callsTo("accept_draft_change_hunks")).toHaveLength(0);
    expect(reads.confirms).toEqual([]);

    const acceptAll = within(bar).getByRole("button", { name: "Accept the rest" });
    await waitFor(() => expect(acceptAll).toBeEnabled());
    await userEvent.click(acceptAll);
    await userEvent.click(await screen.findByRole("button", { name: "Confirm write to main" }));
    await waitFor(() => expect(callsTo("accept_draft_change_hunks")).toHaveLength(1));
    expect(callsTo("accept_draft_change_hunks")[0]).toEqual({
      proposalId: "p1",
      hunkIds: ["h1", "h2"],
      feedback: null,
    });
    // MBW-FR-DBGA: two changes, one confirmation, and no accept of one change.
    expect(reads.confirms).toEqual(["main"]);
    expect(callsTo("accept_draft_change_hunk")).toHaveLength(0);
  });

  it("NAW-FR-04, MBW-FR-DBGA, MBW-FR-XBJS: a rename from the title waits for the confirmation, a cancel invokes no rename, and a confirm invokes it once", async () => {
    const reads = scriptedReads(mainGuard());
    const { onNameChanged } = renderWorkspace();
    render(<MainBranchWriteHost />);

    const rename = async () => {
      await userEvent.click(await screen.findByRole("button", { name: /artifact-window/ }));
      const field = screen.getByLabelText("Change name");
      await userEvent.clear(field);
      await userEvent.type(field, "agent personas{Enter}");
    };

    await rename();
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("You asked to rename an item.");
    expect(callsTo("rename_draft")).toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(currentMainBranchWrite()).toBeNull());
    expect(callsTo("rename_draft")).toHaveLength(0);
    expect(onNameChanged).not.toHaveBeenCalled();
    expect(reads.confirms).toEqual([]);

    // The field stays open with the typed text, so the author can press Enter again.
    await userEvent.type(screen.getByLabelText("Change name"), "{Enter}");
    await userEvent.click(await screen.findByRole("button", { name: "Confirm write to main" }));
    await waitFor(() => expect(callsTo("rename_draft")).toHaveLength(1));
    expect(reads.confirms).toEqual(["main"]);
    await waitFor(() => expect(onNameChanged).toHaveBeenCalledTimes(1));
  });
});
