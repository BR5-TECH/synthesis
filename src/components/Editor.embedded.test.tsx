/**
 * The Editor as the document of the Dashboard side, and the undo of an
 * acceptance (`DSD-dashboard-side.md` DSD-FR-POHR, DSD-FR-UUQS, DSD-FR-OWCO,
 * DSD-FR-NELW; `PCR-prompt-change-review.md` PCR-FR-LKWR, PCR-FR-BJGC,
 * PCR-FR-DMKE; `DCR-draft-change-review.md` DCR-FR-APBE, DCR-FR-JGBZ).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);
const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("./DraftDiscussion/decisionDispatch", () => ({ dispatchDecision: vi.fn(async () => {}) }));

import { Editor } from "./Editor";
import type { EmbeddedEditor } from "./Editor/hunkHost";
import { resetMermaidForTest } from "./markdownMermaidRender";
import { fakeSvg, mermaidApi, resetMermaidMock } from "../test/mermaidMock";
import { EditSessionStore } from "../state/editSessions";
import { resetAgentRegistry } from "../state/agentRegistry";
import { promptHunkCandidateBuffers } from "../state/candidateBuffers";
import { resetDraftDiscussions } from "../state/draftDiscussion";
import { notePromptProposalChanged, proposalsOf, resetPromptProposals } from "../state/promptProposals";
import { resetProposalHunks } from "../state/proposalHunks";
import { resetLogBufferForTest } from "../logging";
import { proposal as fixture } from "../test/promptProposalFixtures";
import type { HunkState, ProposalHunk, PromptChangeProposal } from "../types";

const FILE = "docs/refunds.md";
const OLD = "```mermaid\nflowchart TD\n  A[Ask] --> B[Refund]\n```";
const NEW = "```mermaid\nflowchart TD\n  A[Ask] --> B[Refund] --> C[Tell the shop]\n```";
const BODY = `# Refunds\n\nA shop can refund.\n\n## Steps\n\n${OLD}\n`;
const AT = { discussionId: "d-floor", commentId: "c9" };

const hunk = (id: string, before: string, after: string, over: Partial<ProposalHunk>): ProposalHunk => {
  const start = BODY.indexOf(before);
  const anchor = { lead: "", trail: "", hint_start: start, hint_end: start + before.length };
  return { id, kind: "replace", revision: 0, before, after, anchor, ...over };
};
const HUNKS = [
  hunk("h1", "A shop can refund.", "A shop can refund in parts.", { title: "Refund in parts" }),
  hunk("h2", OLD, NEW, { diagram: true, title: "A step for the shop" }),
];

function proposal(states: HunkState[], undoable: string[] | null = null): PromptChangeProposal {
  const counts = { pending: 0, accepted: 0, rejected: 0, discussing: 0, withdrawn: 0 };
  for (const state of states) counts[state] += 1;
  return fixture({
    artifactId: FILE,
    path: FILE,
    state: counts.pending + counts.discussing > 0 ? "pending" : "accepted",
    hunkCount: states.length,
    counts,
    undoable,
    ledger: states.map((state, at) => ({ id: `h${at + 1}`, kind: "replace", state, edited: false, revision: 0 })),
  });
}

/** The proposal as the backend holds it, and what an undo answers. */
let held: PromptChangeProposal;
let undo: () => Promise<unknown>;
/** The text of the file on disk. */
let body: string;
const selection = vi.spyOn(window, "getSelection");
const outcome = (next: PromptChangeProposal) => {
  held = next;
  return Promise.resolve({ proposal: next, resolved: next.state !== "pending", originKind: "artifact_discussion" });
};
const calls = (cmd: string) => invokeMock.mock.calls.filter(([name]) => name === cmd).map(([, args]) => args);

beforeEach(() => {
  resetLogBufferForTest();
  resetPromptProposals();
  resetProposalHunks();
  resetDraftDiscussions();
  resetAgentRegistry();
  resetMermaidForTest();
  resetMermaidMock();
  promptHunkCandidateBuffers.clear();
  // A drawing with the nodes as Mermaid names them.
  mermaidApi.render.mockImplementation(async (id: string, source: string) => {
    const nodes = [...new Set(source.match(/\b[A-C](?=\[)/g))].map(
      (node, at) => `<g class="node" id="${id}-flowchart-${node}-${at}"><rect></rect><g class="label"></g></g>`,
    );
    return { svg: fakeSvg(id, source).replace("</svg>", `${nodes.join("")}</svg>`) };
  });
  selection.mockReturnValue(null);
  body = BODY;
  held = proposal(["pending", "pending"]);
  undo = () => outcome(proposal(["pending", "pending"]));
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "load_artifact_contents_by_id":
        return Promise.resolve({ body, checksum: `ck-${body.length}` });
      case "list_prompt_change_proposals":
        return Promise.resolve([held]);
      case "load_prompt_change_proposal_hunks":
        return Promise.resolve({ hunks: HUNKS, resolutions: [], checksum: "hk", legacy: false });
      case "set_prompt_change_hunk_discussing":
        return Promise.resolve(held);
      case "accept_prompt_change_hunk":
        return outcome(proposal(["accepted", "pending"], ["h1"]));
      case "reject_prompt_change_hunk":
        return outcome(proposal(["accepted", "rejected"], ["h1"]));
      case "undo_prompt_change_acceptance":
        return undo();
      case "load_app_preferences":
        return Promise.resolve({});
      default:
        return Promise.reject(new Error(`unexpected command ${cmd} ${JSON.stringify(args)}`));
    }
  });
});
afterEach(() => {
  cleanup();
  mermaidApi.render.mockReset();
  mermaidApi.render.mockImplementation(async (id: string, source: string) => ({ svg: fakeSvg(id, source) }));
});

let sessions: EditSessionStore;
function embed(over: Partial<EmbeddedEditor> = {}) {
  sessions = new EditSessionStore();
  const host = {
    lockWhileProposal: true,
    agentName: "Gerald",
    decidedAt: AT,
    onDiscussHunk: vi.fn(),
    onAskStep: vi.fn(),
    onAskPassage: vi.fn(),
    ...over,
  };
  render(<Editor artifactId={FILE} sessions={sessions} embedded={host} />);
  return host;
}
const button = (name: string | RegExp) => screen.findByRole("button", { name });

describe("an embedded Editor", () => {
  it("DSD-FR-POHR, DSD-FR-UUQS, PCR-FR-BJGC: shows the review with no toolbar row, and the text is locked while edits wait", async () => {
    embed();
    expect(await screen.findByRole("region", { name: "Proposed edits" })).toBeInTheDocument();
    expect(screen.getByText("2 edits wait. The text is read-only until you decide them.")).toBeInTheDocument();
    expect(document.querySelector(".editor__toolbar")).toBeNull();
    expect(screen.queryByTestId("editor-discussion-split")).toBeNull();
    expect(document.querySelector(".editor .ProseMirror")).toHaveAttribute("contenteditable", "false");
    // PCP-FR-XDXJ: the review names the edit by its title.
    expect(screen.getByTestId("review-title")).toHaveTextContent("Refund in parts");
  });

  it("DSD-FR-UUQS: with no edits that wait, the text takes typing and no line shows", async () => {
    held = proposal(["accepted", "accepted"]);
    embed();
    await waitFor(() => expect(proposalsOf(FILE)).toHaveLength(1));
    await waitFor(() =>
      expect(document.querySelector(".editor .ProseMirror")).toHaveAttribute("contenteditable", "true"),
    );
    expect(screen.queryByText(/read-only/)).toBeNull();
  });

  it("PCR-FR-LKWR, DSD-FR-OWCO, CTL-FR-FCTC: Discuss goes to the host and holds the edit; a decision names where it was made", async () => {
    const host = embed();
    fireEvent.click(await button(/Discuss/));
    expect(host.onDiscussHunk).toHaveBeenCalledWith({
      proposalId: "prop-1",
      hunkId: "h1",
      path: FILE,
      title: "Refund in parts",
      position: 1,
      total: 2,
    });
    expect(calls("set_prompt_change_hunk_discussing")).toEqual([
      { proposalId: "prop-1", hunkId: "h1", discussing: true },
    ]);
    fireEvent.click(await button("Accept"));
    await waitFor(() =>
      expect(calls("accept_prompt_change_hunk")).toEqual([
        { proposalId: "prop-1", hunkId: "h1", feedback: null, decidedAt: AT },
      ]),
    );
  });

  it("DCR-FR-KDBG, DCR-FR-APBE, DCR-FR-JGBZ: the steps have marks, Current draws the old diagram, and a step asks the agent", async () => {
    const host = embed();
    const drawn = await screen.findByRole("group", { name: "Proposed Mermaid diagram" });
    const names = (figure: HTMLElement) =>
      within(figure).getAllByRole("button").map((step) => step.getAttribute("aria-label"));
    expect(names(drawn)).toEqual(["Ask", "Refund, changed step", "Tell the shop, new step"]);

    // One step takes the Tab key. The arrow keys reach the others.
    const step = (name: string) => within(drawn).getByRole("button", { name });
    act(() => step("Ask").focus());
    fireEvent.keyDown(step("Ask"), { key: "ArrowRight" });
    fireEvent.keyDown(step("Refund, changed step"), { key: "ArrowDown" });
    const last = step("Tell the shop, new step");
    expect(last).toHaveFocus();
    fireEvent.keyDown(last, { key: "Enter" });
    fireEvent.keyDown(await button("Ask Gerald"), { key: "Escape" });
    expect(screen.queryByRole("button", { name: "Ask Gerald" })).toBeNull();
    expect(last).toHaveFocus();
    fireEvent.click(last);
    const ask = await button("Ask Gerald");
    expect(ask).toHaveFocus();
    // The step put its edit under review, so the chip is on the diagram now.
    expect(await screen.findByTestId("hunk-chip-steps")).toHaveTextContent("1 step new, 1 changed");
    fireEvent.click(ask);
    expect(host.onAskStep).toHaveBeenCalledWith({
      proposalId: "prop-1",
      hunkId: "h2",
      path: FILE,
      diagramName: "A step for the shop",
      step: { id: "C", label: "Tell the shop" },
    });

    fireEvent.click(await button("Current"));
    expect(names(await screen.findByRole("group", { name: "Current Mermaid diagram" }))).toEqual([
      "Ask",
      "Refund, changed step",
    ]);
    expect(calls("accept_prompt_change_hunk")).toEqual([]);
  });

  it("DSD-FR-NELW: a selection in the locked text asks the agent, with the section that holds it", async () => {
    const host = embed();
    await screen.findByText(/^2 edits wait/);
    selection.mockReturnValue({ toString: () => "can refund", rangeCount: 0 } as unknown as Selection);
    fireEvent.mouseUp(screen.getByLabelText("artifact body"));
    fireEvent.click(await button("Ask Gerald"));
    expect(host.onAskPassage).toHaveBeenCalledWith({ quote: "can refund", section: "Refunds" });
  });
});

describe("the undo of an acceptance (PCR-FR-DMKE)", () => {
  it("PCR-FR-DMKE: the foot offers Undo after an acceptance; a refusal says why, and an undo takes the offer away", async () => {
    embed();
    fireEvent.click(await button("Accept"));
    const foot = await screen.findByTestId("accepted-edits");
    expect(foot).toHaveTextContent("1 edit accepted");

    undo = () => Promise.reject("file_changed");
    fireEvent.click(within(foot).getByRole("button", { name: "Undo" }));
    expect(await within(foot).findByRole("alert")).toHaveTextContent(/^The file changed after you accepted/);

    undo = () => outcome(proposal(["pending", "pending"]));
    fireEvent.click(within(foot).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(screen.queryByTestId("accepted-edits")).toBeNull());
    expect(calls("undo_prompt_change_acceptance").slice(-1)).toEqual([{ proposalId: "prop-1", decidedAt: AT }]);
    expect(await screen.findByText(/^2 edits wait/)).toBeInTheDocument();
  });

  it("PCP-FR-NTEQ, PCR-FR-LAGZ: an undo made on a card brings the text of the file back in the open document", async () => {
    held = proposal(["accepted", "accepted"], ["h1", "h2"]);
    body = BODY.replace("A shop can refund.", "A shop can refund in parts.");
    embed();
    await waitFor(() => expect(sessions.get(FILE)?.buffer).toContain("in parts"));
    await waitFor(() => expect(proposalsOf(FILE)).toHaveLength(1));
    body = BODY;
    act(() => notePromptProposalChanged({ artifactId: FILE, proposal: proposal(["pending", "pending"]) }));
    await waitFor(() => expect(sessions.get(FILE)?.buffer).toBe(BODY));
  });

  it("PCR-FR-DMKE: the next decision ends the offer", async () => {
    embed();
    fireEvent.click(await button("Accept"));
    await screen.findByTestId("accepted-edits");
    fireEvent.click(await button("Reject"));
    await waitFor(() => expect(screen.queryByTestId("accepted-edits")).toBeNull());
  });
});
