/**
 * The in-place review of a proposal to a prompt or DOC file, in its Editor tab
 * (`PCR-prompt-change-review.md` PCR-FR-QHZN, PCR-FR-WLTE, PCR-FR-SKRV,
 * PCR-FR-AXPW, PCR-FR-LGVY, PCR-FR-14, PCR-FR-16; `PCP-prompt-change-proposals.md`
 * PCP-FR-ZIHB, PCP-FR-XTSA; `EDT-editor.md` EDT-FR-RWTG,
 * EDT-FR-RCHS; `ESH-editor-source-files.md` ESH-FR-SRVW; `DCR-draft-change-review.md`
 * DCR-FR-GNRL).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
const dispatchMock = vi.fn(async (..._args: unknown[]) => {});
vi.mock("./Editor/OpenApiSwagger", () => ({
  default: () => <div data-testid="swagger-mock" />,
}));
vi.mock("./DraftDiscussion/decisionDispatch", () => ({
  dispatchDecision: (...args: unknown[]) => dispatchMock(...args),
}));

import { Editor } from "./Editor";
import { MainBranchWriteHost } from "./MainBranchWrite";
import { mainGuard, scriptedReads } from "../test/mainBranchWriteFixtures";
import { EditSessionStore } from "../state/editSessions";
import { notePromptProposalChanged, resetPromptProposals } from "../state/promptProposals";
import { promptHunkCandidateBuffers } from "../state/candidateBuffers";
import {
  artifactReviewKey,
  draftDiscussionState,
  resetDraftDiscussions,
} from "../state/draftDiscussion";
import { resetProposalHunks } from "../state/proposalHunks";
import { resetLogBufferForTest } from "../logging";
import { proposal as fixture } from "../test/promptProposalFixtures";
import type {
  HunkState,
  ProposalHunk,
  ProposalHunks,
  PromptChangeProposal,
  PromptDecisionOutcome,
} from "../types";

const MD = "prompts/review.md";
const MD_BODY = "# Review\n\nThe original line.\n\nA second line.\n";
const TXT = "docs/notes.txt";
const TXT_BODY = "alpha\nbeta\ngamma\n";

function hunk(over: Partial<ProposalHunk>): ProposalHunk {
  return {
    id: "h1",
    kind: "replace",
    revision: 0,
    before: "The original line.",
    after: "A better line.",
    anchor: { lead: "# Review\n\n", trail: "", hint_start: 10, hint_end: 28 },
    ...over,
  };
}

const MD_HUNKS: ProposalHunk[] = [
  hunk({ id: "h1" }),
  hunk({
    id: "h2",
    before: "A second line.",
    after: "A sharper second line.",
    anchor: { lead: "line.\n\n", trail: "", hint_start: 30, hint_end: 44 },
  }),
];
const TXT_HUNKS: ProposalHunk[] = [
  hunk({
    id: "h1",
    before: "beta",
    after: "BETA",
    anchor: { lead: "alpha\n", trail: "", hint_start: 6, hint_end: 10 },
  }),
];

function proposalFor(
  artifactId: string,
  states: HunkState[],
  over: Partial<PromptChangeProposal> = {},
): PromptChangeProposal {
  const counts = { pending: 0, accepted: 0, rejected: 0, discussing: 0, withdrawn: 0 };
  for (const s of states) counts[s] += 1;
  const undecided = counts.pending + counts.discussing > 0;
  return fixture({
    id: "prop-1",
    artifactId,
    path: artifactId,
    state: undecided ? "pending" : counts.accepted > 0 ? "accepted" : "rejected",
    hunkCount: states.length,
    counts,
    ledger: states.map((state, at) => ({
      id: `h${at + 1}`,
      kind: "replace",
      state,
      edited: false,
      revision: 0,
    })),
    ...over,
  });
}

interface Backend {
  bodies: Record<string, string>;
  proposals: PromptChangeProposal[];
  hunks: ProposalHunks;
  /** What each decision answers; a string is a typed refusal. */
  accept: (hunkId: string) => PromptDecisionOutcome | string;
  /**
   * PCP-FR-ZIHB / PCP-FR-XTSA: what Accept the rest answers for the changes it
   * names. A string is the typed refusal of the first change.
   */
  acceptMany: (hunkIds: string[]) => PromptDecisionOutcome | string;
  reject: (hunkId: string) => PromptDecisionOutcome | string;
}

let backend: Backend;
let version = 1;

const callsTo = (cmd: string) =>
  invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const order = () => invokeMock.mock.calls.map((c) => c[0] as string);

function outcome(
  states: HunkState[],
  resolved: boolean,
  artifactId = MD,
): PromptDecisionOutcome {
  return {
    proposal: proposalFor(artifactId, states),
    resolved,
    commentId: resolved ? "c-decision" : undefined,
    originKind: "artifact_comment",
  };
}

function answer(value: unknown): Promise<unknown> {
  return typeof value === "string" ? Promise.reject(value) : Promise.resolve(value);
}

function wire() {
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "load_artifact_contents_by_id": {
        const id = String(args.id);
        return Promise.resolve({ body: backend.bodies[id] ?? "", checksum: `ck-${version}` });
      }
      case "save_artifact_contents":
        backend.bodies[String(args.id)] = String(args.body);
        version += 1;
        return Promise.resolve({ checksum: `ck-${version}` });
      case "list_prompt_change_proposals":
        return Promise.resolve(backend.proposals);
      case "load_prompt_change_proposal_hunks":
        return Promise.resolve(backend.hunks);
      case "accept_prompt_change_hunk":
        return answer(backend.accept(String(args.hunkId)));
      case "accept_prompt_change_hunks":
        return answer(backend.acceptMany(args.hunkIds as string[]));
      case "reject_prompt_change_hunk":
        return answer(backend.reject(String(args.hunkId)));
      case "decline_prompt_change_proposal":
        return Promise.resolve(outcome(backend.proposals[0].ledger.map(() => "rejected"), true));
      case "edit_prompt_change_hunk":
        return Promise.resolve({ checksum: "hk-2" });
      case "complete_prompt_change_decision":
        return Promise.resolve(outcome(["accepted"], true));
      case "list_comment_threads":
      case "list_discussions":
      case "list_agent_turns":
      case "list_recoverable_agent_turn_failures":
      case "list_personal_agents":
      case "list_project_agents":
        return Promise.resolve([]);
      case "load_app_preferences":
        return Promise.resolve({});
      default:
        return Promise.reject(new Error(`unexpected command ${cmd}`));
    }
  });
}

function renderTab(artifactId: string, sessions: EditSessionStore) {
  return render(
    <Editor
      artifactId={artifactId}
      artifactName={artifactId.split("/").pop()}
      sessions={sessions}
      showComments={false}
      showActions={false}
    />,
  );
}

let sessions: EditSessionStore;

beforeEach(() => {
  invokeMock.mockReset();
  dispatchMock.mockClear();
  resetLogBufferForTest();
  resetPromptProposals();
  resetProposalHunks();
  resetDraftDiscussions();
  promptHunkCandidateBuffers.clear();
  version = 1;
  backend = {
    bodies: { [MD]: MD_BODY, [TXT]: TXT_BODY },
    proposals: [],
    hunks: { hunks: MD_HUNKS, resolutions: [], checksum: "hk-1", legacy: false },
    accept: () => outcome(["accepted", "pending"], false),
    acceptMany: () => outcome(["accepted", "accepted"], true),
    reject: () => outcome(["rejected", "pending"], false),
  };
  sessions = new EditSessionStore();
  wire();
});

afterEach(() => {
  cleanup();
  promptHunkCandidateBuffers.clear();
});

function withMd(states: HunkState[] = ["pending", "pending"]) {
  backend.proposals = [proposalFor(MD, states)];
  backend.hunks = { hunks: MD_HUNKS, resolutions: [], checksum: "hk-1", legacy: false };
}

function withTxt(legacy = false) {
  backend.proposals = [proposalFor(TXT, ["pending"])];
  backend.hunks = { hunks: TXT_HUNKS, resolutions: [], checksum: "hk-1", legacy };
}

describe("PCR-FR-QHZN: the review renders in place", () => {
  it("PCR-FR-QHZN, DCR-FR-GNRL: renders the draft's review bar in the document column, with no dialog and no scrim", async () => {
    withMd();
    const { container } = renderTab(MD, sessions);
    const bar = await screen.findByRole("region", { name: "Proposed edits" });
    expect(container.querySelector(".editor__column, .editor-tab")?.contains(bar)).toBe(true);
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 2");
    // DCR-FR-27: said about the file, in the draft's words.
    expect(screen.getByTestId("review-standing")).toHaveTextContent("The file has not changed.");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { name: "Accept the rest" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Reject all" })).toBeEnabled();
  });

  it("PCR-FR-16: a proposal that arrives in an open tab enters review with nothing to activate", async () => {
    renderTab(MD, sessions);
    await waitFor(() => expect(callsTo("list_prompt_change_proposals")).toHaveLength(1));
    expect(screen.queryByRole("region", { name: "Proposed edits" })).toBeNull();
    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["pending", "pending"]) });
    });
    expect(await screen.findByRole("region", { name: "Proposed edits" })).toBeInTheDocument();
    expect(screen.getByTestId("editor-prompt-proposal-indication")).toBeInTheDocument();
  });

  it("PCR-FR-QHZN: the review goes when no change is undecided", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["accepted", "rejected"]) });
    });
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Proposed edits" })).toBeNull(),
    );
    expect(screen.queryByTestId("editor-prompt-proposal-indication")).toBeNull();
  });
});

describe("PCR-FR-LAGZ: a change accepted elsewhere", () => {
  it("PCR-FR-LAGZ, DPC-FR-TVKX, PCR-FR-PFOW: a session with no unsaved edit takes the file's new text", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    const reads = callsTo("load_artifact_contents_by_id").length;
    backend.bodies[MD] = "# Review\n\nThe accepted line.\n\nA second line.\n";
    version += 1;
    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["accepted", "pending"]) });
    });
    await waitFor(() =>
      expect(callsTo("load_artifact_contents_by_id").length).toBeGreaterThan(reads),
    );
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);
    await waitFor(() => expect(sessions.get(MD)?.buffer).toContain("The accepted line."));
  });

  it("PCR-FR-LAGZ, DPC-FR-TVKX: a session with an unsaved edit keeps it, writes nothing over the file, and raises the external-change modal", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    act(() => {
      sessions.update(MD, { buffer: `${MD_BODY}Typed by the author.\n`, dirty: true });
    });
    // The tool wrote the file through the self-write path.
    backend.bodies[MD] = "# Review\n\nThe accepted line.\n\nA second line.\n";
    version += 1;
    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["accepted", "pending"]) });
    });
    await waitFor(() => expect(sessions.get(MD)?.conflict).toBe(true));
    expect(sessions.get(MD)?.buffer).toContain("Typed by the author.");
    expect(sessions.get(MD)?.dirty).toBe(true);
    // EDT-FR-70: the write of the buffer waits for the author's choice.
    expect(await sessions.flush(MD)).toEqual({ ok: false, blocked: "conflict", artifactId: MD });
    expect(callsTo("save_artifact_contents")).toHaveLength(0);
    expect(backend.bodies[MD]).toContain("The accepted line.");
  });

  it("PCR-FR-LAGZ: the first reading of a proposal with an accepted change reads nothing again", async () => {
    withMd(["accepted", "pending"]);
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    await act(async () => {});
    expect(callsTo("load_artifact_contents_by_id")).toHaveLength(1);
    expect(sessions.get(MD)?.conflict).toBe(false);
  });

  it("PCR-FR-LAGZ: a rejection elsewhere reads nothing again", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    const reads = callsTo("load_artifact_contents_by_id").length;
    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["rejected", "pending"]) });
    });
    expect(callsTo("load_artifact_contents_by_id").length).toBe(reads);
  });
});

describe("PCR-FR-AXPW: deciding one change", () => {
  it("PCR-FR-AXPW, DCR-FR-CXZG, PCP-FR-ZIHB: Accept the rest accepts every change with one accept_prompt_change_hunks call, then resets the session to the file", async () => {
    withMd();
    backend.acceptMany = () => {
      backend.bodies[MD] = MD_BODY.replace("The original line.", "A better line.").replace(
        "A second line.",
        "A sharper second line.",
      );
      return outcome(["accepted", "accepted"], true);
    };
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    const loadsBefore = callsTo("load_artifact_contents_by_id").length;

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });

    // PCP-FR-ZIHB: one call names every undecided change, in proposal order.
    await waitFor(() =>
      expect(callsTo("accept_prompt_change_hunks")).toEqual([
        { proposalId: "prop-1", hunkIds: ["h1", "h2"], feedback: null },
      ]),
    );
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);
    // EXC-FR-UVJY: the session takes what the file now holds.
    await waitFor(() =>
      expect(callsTo("load_artifact_contents_by_id").length).toBeGreaterThan(loadsBefore),
    );
    await waitFor(() => expect(sessions.get(MD)?.buffer).toContain("A sharper second line."));
    expect(sessions.get(MD)?.buffer).toContain("A better line.");
    expect(sessions.get(MD)?.dirty).toBe(false);
  });

  it("PCR-FR-AXPW, MBW-FR-DBGA, PCP-FR-ZIHB: Accept the rest on a main branch asks for the confirmation once, a cancel accepts nothing and lifts the quiesce, and a confirm accepts every change in one call", async () => {
    const reads = scriptedReads(mainGuard());
    withMd();
    backend.acceptMany = () => {
      backend.bodies[MD] = MD_BODY.replace("The original line.", "A better line.");
      return outcome(["accepted", "accepted"], true);
    };
    renderTab(MD, sessions);
    render(<MainBranchWriteHost />);
    await screen.findByRole("region", { name: "Proposed edits" });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("You asked to accept a change.");
    expect(callsTo("accept_prompt_change_hunks")).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(callsTo("accept_prompt_change_hunks")).toHaveLength(0);
    expect(sessions.get(MD)?.quiesced).toBeFalsy();

    const acceptAll = screen.getByRole("button", { name: "Accept the rest" });
    await waitFor(() => expect(acceptAll).toBeEnabled());
    await act(async () => {
      fireEvent.click(acceptAll);
    });
    fireEvent.click(await screen.findByRole("button", { name: "Confirm write to main" }));
    await waitFor(() =>
      expect(callsTo("accept_prompt_change_hunks")).toEqual([
        { proposalId: "prop-1", hunkIds: ["h1", "h2"], feedback: null },
      ]),
    );
    // MBW-FR-DBGA: one confirmation for the whole batch, not one per change.
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(reads.confirms).toEqual(["main"]);
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);
  });

  it("PCR-FR-AXPW, PCR-FR-LAGZ, MBW-FR-DBGA: a cancelled accept leaves the change open to an accept elsewhere, and the session takes the file's text", async () => {
    scriptedReads(mainGuard());
    withMd();
    renderTab(MD, sessions);
    render(<MainBranchWriteHost />);
    await screen.findByRole("region", { name: "Proposed edits" });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(callsTo("accept_prompt_change_hunks")).toHaveLength(0);
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);

    const reads = callsTo("load_artifact_contents_by_id").length;
    backend.bodies[MD] = "# Review\n\nThe accepted line.\n\nA second line.\n";
    version += 1;
    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["accepted", "pending"]) });
    });
    await waitFor(() =>
      expect(callsTo("load_artifact_contents_by_id").length).toBeGreaterThan(reads),
    );
    await waitFor(() => expect(sessions.get(MD)?.buffer).toContain("The accepted line."));
  });

  it("PCR-FR-AXPW, EDT-FR-81, PCP-FR-ZIHB: an unsaved edit is written before Accept the rest asks for the acceptance", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    await act(async () => {
      const session = sessions.ensure(MD);
      session.buffer = `${MD_BODY}An edit of the author's.\n`;
      sessions.update(MD, { dirty: true });
    });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });
    await waitFor(() => expect(callsTo("accept_prompt_change_hunks")).toHaveLength(1));
    const calls = order();
    expect(calls.indexOf("save_artifact_contents")).toBeGreaterThan(-1);
    expect(calls.indexOf("save_artifact_contents")).toBeLessThan(
      calls.indexOf("accept_prompt_change_hunks"),
    );
  });

  it("DCR-FR-CXZG, PCP-FR-XTSA, PCR-FR-AXPW: an Accept the rest that stops at a refused change says the refusal in the file's words and moves the review to that change", async () => {
    withMd();
    // PCP-FR-XTSA: the first change landed, and the second stopped the batch.
    backend.acceptMany = () => ({
      ...outcome(["accepted", "pending"], false),
      stopped: { hunkId: "h2", error: "anchor_lost" },
    });
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    const reads = callsTo("load_artifact_contents_by_id").length;

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The text this edit alters is no longer in the file.",
    );
    expect(callsTo("accept_prompt_change_hunks")).toEqual([
      { proposalId: "prop-1", hunkIds: ["h1", "h2"], feedback: null },
    ]);
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);
    // DCR-FR-CXZG: the review moves to the change that stopped the batch.
    await waitFor(() =>
      expect(draftDiscussionState(artifactReviewKey(MD)).focusedHunkId).toBe("h2"),
    );
    // The part of the batch that landed wrote the file, so the session takes
    // the file's new text.
    await waitFor(() =>
      expect(callsTo("load_artifact_contents_by_id").length).toBeGreaterThan(reads),
    );
    expect(sessions.get(MD)?.quiesced).toBe(false);
  });

  it("DCR-FR-CXZG, PCP-FR-XTSA, PCR-FR-AXPW: an Accept the rest refused at its first change accepts nothing, says the refusal in the file's words, and resets nothing", async () => {
    withMd();
    // PCP-FR-XTSA: a refused first change refuses the whole call.
    backend.acceptMany = () => "anchor_lost";
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    const loadsBefore = callsTo("load_artifact_contents_by_id").length;

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The text this edit alters is no longer in the file.",
    );
    expect(callsTo("accept_prompt_change_hunks")).toHaveLength(1);
    // A refusal resets nothing: the file is read no second time for it.
    expect(callsTo("load_artifact_contents_by_id")).toHaveLength(loadsBefore);
    expect(sessions.get(MD)?.quiesced).toBe(false);
    expect(dispatchMock).not.toHaveBeenCalled();
  });

  it("PCR-FR-QHZN: Reject all declines the proposal and writes nothing", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Reject all" }));
    });

    await waitFor(() =>
      expect(callsTo("decline_prompt_change_proposal")).toEqual([
        { proposalId: "prop-1", feedback: null },
      ]),
    );
    expect(callsTo("save_artifact_contents")).toHaveLength(0);
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);
    expect(callsTo("accept_prompt_change_hunks")).toHaveLength(0);
  });

  it("PCR-FR-14, PCP-FR-ZIHB: an Accept the rest that leaves a change undecided dispatches nothing; the one that resolves the proposal dispatches", async () => {
    withMd();
    // The first batch stops at h2, so the proposal stays open. The second
    // batch names h2 alone and resolves the proposal.
    backend.acceptMany = (hunkIds) =>
      hunkIds.length === 2
        ? { ...outcome(["accepted", "pending"], false), stopped: { hunkId: "h2", error: "anchor_lost" } }
        : outcome(["accepted", "accepted"], true);
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });
    // The stated refusal shows that the first batch has ended.
    await screen.findByRole("alert");
    expect(dispatchMock).not.toHaveBeenCalled();

    const acceptAll = screen.getByRole("button", { name: "Accept the rest" });
    await waitFor(() => expect(acceptAll).toBeEnabled());
    await act(async () => {
      fireEvent.click(acceptAll);
    });

    await waitFor(() =>
      expect(callsTo("accept_prompt_change_hunks")).toEqual([
        { proposalId: "prop-1", hunkIds: ["h1", "h2"], feedback: null },
        { proposalId: "prop-1", hunkIds: ["h2"], feedback: null },
      ]),
    );
    await waitFor(() => expect(dispatchMock).toHaveBeenCalledTimes(1));
    const [dispatched, decision] = dispatchMock.mock.calls[0] as [
      PromptChangeProposal,
      PromptDecisionOutcome,
    ];
    expect(dispatched.id).toBe("prop-1");
    expect(decision.commentId).toBe("c-decision");
  });

  it("PCR-FR-15, PCP-FR-ZIHB: an Accept the rest whose comment is owed says so at the foot of the column and retries the comment alone", async () => {
    withMd(["pending"]);
    backend.hunks = { hunks: [MD_HUNKS[0]], resolutions: [], checksum: "hk-1", legacy: false };
    backend.acceptMany = () => "acceptance_incomplete";
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Accept the rest" }));
    });
    // The record the backend reports past the commit point.
    await act(async () => {
      notePromptProposalChanged({
        artifactId: MD,
        proposal: proposalFor(MD, ["accepted"], { commentOwed: true }),
      });
    });

    const owed = await screen.findByRole("region", { name: "Decision comment owed" });
    expect(owed).toHaveTextContent("The change was applied to this file.");
    await act(async () => {
      fireEvent.click(within(owed).getByRole("button", { name: "Try again" }));
    });
    await waitFor(() =>
      expect(callsTo("complete_prompt_change_decision")).toEqual([{ proposalId: "prop-1" }]),
    );
    // The retry asks for the comment alone, and accepts nothing again.
    expect(callsTo("accept_prompt_change_hunks")).toEqual([
      { proposalId: "prop-1", hunkIds: ["h1"], feedback: null },
    ]);
    expect(callsTo("accept_prompt_change_hunk")).toHaveLength(0);
    await waitFor(() => expect(dispatchMock).toHaveBeenCalledTimes(1));
  });
});

describe("PCR-FR-PFOW: a decision by tool that settles", () => {
  it("PCR-FR-PFOW, PCR-FR-KCVC, PCP-FR-17: the events of a settled acceptance by tool leave no owed statement", async () => {
    withMd(["pending"]);
    backend.hunks = { hunks: [MD_HUNKS[0]], resolutions: [], checksum: "hk-1", legacy: false };
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });

    // The event at the commit point, then the event after the comment landed.
    await act(async () => {
      notePromptProposalChanged({
        artifactId: MD,
        proposal: proposalFor(MD, ["accepted"], { commentOwed: true }),
      });
    });
    expect(await screen.findByRole("region", { name: "Decision comment owed" })).toBeInTheDocument();
    await act(async () => {
      notePromptProposalChanged({
        artifactId: MD,
        proposal: proposalFor(MD, ["accepted"], { commentOwed: false }),
      });
    });
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Decision comment owed" })).toBeNull(),
    );
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(callsTo("complete_prompt_change_decision")).toHaveLength(0);
  });
});

describe("PCR-FR-WLTE: the rich surface only", () => {
  it("PCR-FR-WLTE, EDT-FR-RCHS: a Markdown file showing raw text switches to rich", async () => {
    withMd();
    sessions.ensure(MD);
    sessions.update(MD, { mode: "text" });
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    await waitFor(() => expect(sessions.get(MD)?.mode).toBe("wysiwyg"));
  });

  it("PCR-FR-WLTE, EDT-FR-RWTG: the raw toggle is disabled while a proposal is pending, and states why", async () => {
    withMd();
    renderTab(MD, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    const toggle = screen.getByTestId("editor-mode-toggle");
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveAttribute(
      "title",
      "A proposal is under review. Decide it before you switch to raw text.",
    );

    await act(async () => {
      notePromptProposalChanged({ artifactId: MD, proposal: proposalFor(MD, ["rejected", "rejected"]) });
    });
    await waitFor(() => expect(screen.getByTestId("editor-mode-toggle")).toBeEnabled());
  });
});

const API = "api/openapi.yaml";
const API_LEAD = "openapi: 3.0.3\ninfo:\n  title: ";
const API_BODY = `${API_LEAD}beta\n  version: '1'\npaths: {}\n`;

describe("OAV-FR-YRSL: an OpenAPI file under review", () => {
  it("OAV-FR-YRSL: the review shows on the source surface, the toggle is disabled, and it is enabled again when the proposal closes", async () => {
    backend.bodies[API] = API_BODY;
    backend.proposals = [proposalFor(API, ["pending"])];
    backend.hunks = {
      hunks: [
        hunk({
          id: "h1",
          before: "beta",
          after: "BETA",
          anchor: { lead: API_LEAD, trail: "", hint_start: API_LEAD.length, hint_end: API_LEAD.length + 4 },
        }),
      ],
      resolutions: [],
      checksum: "hk-1",
      legacy: false,
    };
    renderTab(API, sessions);
    expect(await screen.findByTestId("source-review")).toBeInTheDocument();
    const toggle = await screen.findByTestId("openapi-view-toggle");
    expect(toggle).toBeDisabled();
    expect(screen.queryByTestId("openapi-view")).toBeNull();
    await act(async () => {
      notePromptProposalChanged({ artifactId: API, proposal: proposalFor(API, ["rejected"]) });
    });
    await waitFor(() => expect(screen.getByTestId("openapi-view-toggle")).toBeEnabled());
    // The tab opened on the API view, so the API view shows again.
    expect(await screen.findByTestId("swagger-mock")).toBeInTheDocument();
  });
});

describe("PCR-FR-SKRV: the source surface", () => {
  it("PCR-FR-SKRV, ESH-FR-SRVW: a .txt file shows the review on its source surface, read-only, with the draft's decorations", async () => {
    withTxt();
    renderTab(TXT, sessions);
    const surface = await screen.findByTestId("source-review");
    expect(surface).toHaveTextContent("This file is read-only while a proposal is under review.");
    // The editable textarea of the file is not offered while the change stands.
    expect(screen.queryByRole("textbox", { name: "Source" })).toBeNull();
    const struck = await waitFor(() => {
      const el = surface.querySelector(".hunk--del");
      expect(el).not.toBeNull();
      return el as HTMLElement;
    });
    expect(struck).toHaveTextContent("beta");
    const block = within(surface).getByRole("group", { name: /Edit 1 of 1/ });
    expect(block).toHaveClass("hunk", "hunk--add");
    expect(screen.getByTestId("hunk-chip")).toBeInTheDocument();
    // DCR-FR-BQNL, CRL-FR-AYPU: the map stands beside the source surface,
    // which is the scroller, and not in it.
    const map = screen.getByTestId("hunk-gutter-map");
    expect(surface.contains(map)).toBe(false);
    expect(map.parentElement).toBe(surface.parentElement);
    expect(surface.nextElementSibling).toBe(map);
    expect(screen.getByRole("region", { name: "Proposed edits" })).toBeInTheDocument();
    // ESH-FR-LKNM: a source file has no toggle to disable.
    expect(screen.queryByTestId("editor-mode-toggle")).toBeNull();
  });

  it("PCR-FR-SKRV, PCP-FR-EDTW: the proposed text is edited in a plain field, and the edit is written before the decision", async () => {
    withTxt();
    backend.accept = () => outcome(["accepted"], true, TXT);
    renderTab(TXT, sessions);
    const field = await screen.findByRole("textbox", { name: /^Proposed text of Edit 1 of 1/ });
    expect(field).toHaveValue("BETA");

    await act(async () => {
      fireEvent.change(field, { target: { value: "Beta, edited" } });
    });
    await act(async () => {
      fireEvent.click(within(screen.getByTestId("hunk-chip")).getByRole("button", { name: "Accept" }));
    });

    await waitFor(() =>
      expect(callsTo("edit_prompt_change_hunk")).toEqual([
        { proposalId: "prop-1", hunkId: "h1", after: "Beta, edited", baselineChecksum: "hk-1" },
      ]),
    );
    const calls = order();
    expect(calls.indexOf("edit_prompt_change_hunk")).toBeLessThan(
      calls.indexOf("accept_prompt_change_hunk"),
    );
  });

  it("PCR-FR-QHZN: Reject on the chip rejects the one change and writes nothing", async () => {
    withTxt();
    backend.reject = () => outcome(["rejected"], true, TXT);
    renderTab(TXT, sessions);
    const chip = await screen.findByTestId("hunk-chip");
    await act(async () => {
      fireEvent.click(within(chip).getByRole("button", { name: "Reject" }));
    });
    await waitFor(() =>
      expect(callsTo("reject_prompt_change_hunk")).toEqual([
        { proposalId: "prop-1", hunkId: "h1", feedback: null },
      ]),
    );
    expect(callsTo("save_artifact_contents")).toHaveLength(0);
    // The resolving rejection dispatches (PCR-FR-14).
    await waitFor(() => expect(dispatchMock).toHaveBeenCalledTimes(1));
  });

  it("PCR-FR-LGVY: a legacy proposal accepts no edit to its text", async () => {
    withTxt(true);
    renderTab(TXT, sessions);
    const surface = await screen.findByTestId("source-review");
    await waitFor(() => expect(surface.querySelector(".hunk--add")).not.toBeNull());
    expect(within(surface).queryByRole("textbox")).toBeNull();
    expect(surface.querySelector(".hunk--add")).toHaveTextContent("BETA");
  });
});

/** Three changes to the source file, one per line. */
const TXT_THREE: ProposalHunk[] = [
  hunk({
    id: "h1",
    before: "alpha",
    after: "ALPHA",
    anchor: { lead: "", trail: "\nbeta", hint_start: 0, hint_end: 5 },
  }),
  hunk({
    id: "h2",
    before: "beta",
    after: "BETA",
    anchor: { lead: "alpha\n", trail: "", hint_start: 6, hint_end: 10 },
  }),
  hunk({
    id: "h3",
    before: "gamma",
    after: "GAMMA",
    anchor: { lead: "beta\n", trail: "", hint_start: 11, hint_end: 16 },
  }),
];

function withTxtWithdrawn(states: HunkState[] = ["pending", "withdrawn", "pending"]) {
  backend.proposals = [proposalFor(TXT, states)];
  backend.hunks = { hunks: TXT_THREE, resolutions: [], checksum: "hk-1", legacy: false };
}

describe("PCR-FR-QHZN / DCR-FR-OZVU: a withdrawn change is hidden in review", () => {
  it("PCR-FR-QHZN, DCR-FR-OZVU, DCR-FR-11, DCR-FR-BQNL: no decoration, no gutter mark, and the counter does not count it", async () => {
    withTxtWithdrawn();
    renderTab(TXT, sessions);
    const surface = await screen.findByTestId("source-review");
    const map = await screen.findByTestId("hunk-gutter-map");
    await waitFor(() => expect(within(map).getAllByRole("button")).toHaveLength(2));
    // DCR-FR-11: counted over the changes that are not withdrawn.
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 2");
    // No decoration of any kind carries the withdrawn change's text.
    const struck = [...surface.querySelectorAll(".hunk--del")].map((el) => el.textContent);
    expect(struck).toEqual(["alpha", "gamma"]);
    expect(surface).not.toHaveTextContent("BETA");
    expect(within(map).queryByRole("button", { name: /Edit 3 of/ })).toBeNull();
  });

  it("PCR-FR-QHZN, DCR-FR-OZVU, DCR-FR-QPRV: no move visits a withdrawn change", async () => {
    withTxtWithdrawn();
    renderTab(TXT, sessions);
    await screen.findByRole("region", { name: "Proposed edits" });
    await waitFor(() =>
      expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 2"),
    );
    act(() => {
      fireEvent.keyDown(window, { key: "ArrowDown", altKey: true });
    });
    // From the first change the next move skips the withdrawn second one.
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 2 of 2");
    expect(within(screen.getByTestId("hunk-chip")).getByRole("button", { name: "Accept" })).toBeEnabled();
    act(() => {
      fireEvent.keyDown(window, { key: "ArrowDown", altKey: true });
    });
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 2");
  });

  it("PCR-FR-QHZN, DCR-FR-NYDA, DCR-FR-16: hunk_withdrawn from a stale reading renders as a refused decision", async () => {
    withTxtWithdrawn(["pending", "pending", "pending"]);
    backend.accept = () => "hunk_withdrawn";
    renderTab(TXT, sessions);
    const chip = await screen.findByTestId("hunk-chip");
    await act(async () => {
      fireEvent.click(within(chip).getByRole("button", { name: "Accept" }));
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The agent withdrew this edit, so it cannot be decided. Nothing was changed.",
    );
    expect(callsTo("save_artifact_contents")).toHaveLength(0);
    // The decision can be retried, which is what DCR-FR-16 asks of a refusal.
    expect(within(screen.getByTestId("hunk-chip")).getByRole("button", { name: "Accept" })).toBeEnabled();
  });

  it("PCR-FR-QHZN, DCR-FR-WRJP: an update drops an unwritten edit of a changed hunk and draws an added one", async () => {
    withTxtWithdrawn(["pending", "pending"]);
    backend.hunks = { hunks: TXT_THREE.slice(0, 2), resolutions: [], checksum: "hk-1", legacy: false };
    renderTab(TXT, sessions);
    const field = await screen.findByRole("textbox", { name: /^Proposed text of Edit 1 of 2/ });
    // An edit that is still resting, so nothing has written it yet.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await act(async () => {
        fireEvent.change(field, { target: { value: "Alpha, edited" } });
      });
      expect(promptHunkCandidateBuffers.get("prop-1\u0000h1")?.dirty).toBe(true);

      // The agent changes h1 (its revision goes up) and adds h3.
      const updated = proposalFor(TXT, ["pending", "pending", "pending"]);
      updated.ledger[0].revision = 1;
      backend.proposals = [updated];
      backend.hunks = {
        hunks: [{ ...TXT_THREE[0], revision: 1, after: "ALPHA, revised" }, TXT_THREE[1], TXT_THREE[2]],
        resolutions: [],
        checksum: "hk-2",
        legacy: false,
      };
      await act(async () => {
        notePromptProposalChanged({ artifactId: TXT, proposal: updated, cause: "updated" });
      });
      // DCR-FR-WRJP: the unwritten edit is dropped, and no write of it is made.
      expect(promptHunkCandidateBuffers.get("prop-1\u0000h1")).toBeUndefined();
      await act(async () => {
        vi.runOnlyPendingTimers();
      });
      expect(callsTo("edit_prompt_change_hunk")).toHaveLength(0);
    } finally {
      vi.useRealTimers();
    }
    // The added change is drawn and counted in proposal order.
    await waitFor(() =>
      expect(screen.getByTestId("review-counter")).toHaveTextContent("of 3"),
    );
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: /^Proposed text of Edit 1 of 3/ })).toHaveValue(
        "ALPHA, revised",
      ),
    );
    const map = screen.getByTestId("hunk-gutter-map");
    expect(within(map).getAllByRole("button")).toHaveLength(3);
    // DCR-FR-BQNL, CRL-FR-AYPU: beside the document scroller, not in it.
    expect(map.closest(".editor")).toBeNull();
    expect(map.parentElement).toHaveClass("editor__document");
  });
});

describe("DCR-FR-BQNL: a mark of the gutter map shows its change", () => {
  /** The scroller of the review, with a scroll that the test can see. */
  function watchScroll(scroller: HTMLElement) {
    const scrollTo = vi.fn();
    scroller.scrollTo = scrollTo as unknown as HTMLElement["scrollTo"];
    return scrollTo;
  }

  /** Put every part of a change this far down the scroller's content. */
  function placeAt(scroller: HTMLElement, hunkId: string, top: number) {
    const parts = scroller.querySelectorAll<HTMLElement>(`[data-hunk="${hunkId}"]`);
    expect(parts.length).toBeGreaterThan(0);
    for (const part of parts) {
      part.getBoundingClientRect = () =>
        ({ top, bottom: top + 20, left: 0, right: 0, width: 0, height: 20, x: 0, y: top }) as DOMRect;
    }
  }

  /** The offset the scroll asks for: the change, less the headroom above it. */
  const scrolledTo = (top: number) => expect.objectContaining({ top: top - 96 });

  async function marksOf(count: number) {
    const map = await screen.findByTestId("hunk-gutter-map");
    await waitFor(() => expect(within(map).getAllByRole("button")).toHaveLength(count));
    return within(map).getAllByRole("button");
  }

  it("DCR-FR-BQNL, DCR-FR-30: on the source surface, a click on the mark of the change under review scrolls to it", async () => {
    withTxtWithdrawn(["pending", "pending", "pending"]);
    renderTab(TXT, sessions);
    const surface = await screen.findByTestId("source-review");
    const [first, second] = await marksOf(3);
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 3");
    expect(first).toHaveAttribute("aria-current", "true");
    const scrollTo = watchScroll(surface);
    placeAt(surface, "h1", 500);
    placeAt(surface, "h2", 800);

    // The review is on the first change already: the click still scrolls to it.
    fireEvent.click(first);
    await waitFor(() => expect(scrollTo).toHaveBeenCalledTimes(1));
    expect(scrollTo).toHaveBeenLastCalledWith(scrolledTo(500));
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 3");

    // A mark of another change moves the review and scrolls to it.
    fireEvent.click(second);
    await waitFor(() => expect(scrollTo).toHaveBeenCalledTimes(2));
    expect(scrollTo).toHaveBeenLastCalledWith(scrolledTo(800));
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 2 of 3");

    // Each click on the mark of the change under review scrolls again.
    fireEvent.click(second);
    await waitFor(() => expect(scrollTo).toHaveBeenCalledTimes(3));
    fireEvent.click(second);
    await waitFor(() => expect(scrollTo).toHaveBeenCalledTimes(4));
    expect(scrollTo).toHaveBeenLastCalledWith(scrolledTo(800));
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 2 of 3");
  });

  it("DCR-FR-BQNL, DCR-FR-30: in the rich document, a click on the mark of the change under review scrolls to it", async () => {
    withMd();
    renderTab(MD, sessions);
    const [first, second] = await marksOf(2);
    expect(first).toHaveAttribute("aria-current", "true");
    // The rich surface is the one on show, not the source surface.
    expect(screen.queryByTestId("source-review")).toBeNull();
    const scroller = screen.getByTestId("editor-document").querySelector<HTMLElement>(".editor");
    expect(scroller).not.toBeNull();
    expect(scroller).toBeVisible();
    const scrollTo = watchScroll(scroller!);
    placeAt(scroller!, "h1", 300);
    placeAt(scroller!, "h2", 900);

    fireEvent.click(first);
    await waitFor(() => expect(scrollTo).toHaveBeenCalledTimes(1));
    expect(scrollTo).toHaveBeenLastCalledWith(scrolledTo(300));
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 1 of 2");

    fireEvent.click(second);
    await waitFor(() => expect(scrollTo).toHaveBeenCalledTimes(2));
    expect(scrollTo).toHaveBeenLastCalledWith(scrolledTo(900));
    expect(screen.getByTestId("review-counter")).toHaveTextContent("reviewing edit 2 of 2");
  });
});
