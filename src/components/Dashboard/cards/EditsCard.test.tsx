/**
 * The card of the edits of documents (`DCC-decision-cards.md`): its rows, the
 * decision of all of them, the undo, and the next document in the side.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
const listeners = vi.hoisted(() => ({}) as Record<string, ((event: { payload: unknown }) => void)[]>);
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    (listeners[name] ??= []).push(handler);
    return () => void (listeners[name] = (listeners[name] ?? []).filter((h) => h !== handler));
  }),
}));

import { EditSessionStore } from "../../../state/editSessions";
import { notePromptProposalChanged, proposalsOf } from "../../../state/promptProposals";
import { dashboardBackend, said, THREAD_ID, type DashboardBackend } from "../../../test/dashboardFixtures";
import { AT_START, landed, ON_MAIN, placesOf, STREAM, TASK } from "../../../test/editDestinationFixtures";
import { resetEditDestinations } from "../../../state/editDestinations";
import { setStreamFileOpener } from "../../../state/streamFiles";
import type { Comment, HunkState, PromptChangeProposal, ProposalHunk } from "../../../types";
const dispatched = vi.hoisted(() => vi.fn(async (_proposal: { path: string }) => undefined));
vi.mock("../../TaskDiscussion/decisionDispatch", () => ({ dispatchDecision: dispatched }));

import { artifactReviewKey, setFocusedHunk } from "../../../state/taskDiscussion";
import { DocumentPager, documentsWith, nextWaiting } from "../side/DocumentPager";
import { EditsCard, editTitle, sectionAt, stepWords, type EditReference } from "./EditsCard";

const HLD = "docs/HLD.md";
const API = "docs/API.md";
const AT = { discussionId: THREAD_ID, commentId: "c1" };
let backend: DashboardBackend;

const hunk = (id: string, extra: Partial<ProposalHunk> = {}): ProposalHunk => ({
  id,
  kind: "replace",
  revision: 1,
  title: `Edit ${id}`,
  before: "old",
  after: "new",
  anchor: { hint_start: 24, hint_end: 27, lead: "", trail: "" },
  ...extra,
});

/** A proposal whose edits have the given states. */
function proposal(path: string, states: HunkState[], extra: Partial<PromptChangeProposal> = {}): PromptChangeProposal {
  const waits = states.some((s) => s === "pending" || s === "discussing");
  return {
    id: `p-${path}`,
    artifactId: path,
    path,
    agent: { kind: "agent", agentId: "g", handle: "Gerald" },
    rationale: "",
    threadId: THREAD_ID,
    commentId: "c1",
    state: waits ? "pending" : "accepted",
    legacy: false,
    hunkCount: states.length,
    counts: { pending: states.filter((s) => s === "pending").length },
    ledger: states.map((state, n) => ({ id: `h${n + 1}`, state })),
    candidateEdited: false,
    commentOwed: false,
    createdAt: "2026-12-26T12:00:00Z",
    ...extra,
  } as unknown as PromptChangeProposal;
}
const reference = (path: string): EditReference => ({ proposalId: `p-${path}`, artifactId: path, path });

let proposals: Record<string, PromptChangeProposal>;
const onShow = vi.fn();
const onDecided = vi.fn();

beforeEach(() => {
  backend = dashboardBackend(invokeMock, listeners);
  onShow.mockClear();
  onDecided.mockClear();
  dispatched.mockClear();
  proposals = { [HLD]: proposal(HLD, ["pending", "pending"]), [API]: proposal(API, ["pending"]) };
  Object.assign(backend.answers, {
    list_prompt_change_proposals: ({ artifactId }: { artifactId: string }) => [proposals[artifactId]],
    load_prompt_change_proposal_hunks: ({ proposalId }: { proposalId: string }) => ({
      hunks: Object.values(proposals)
        .find((p) => p.id === proposalId)!
        .ledger.map((row) => hunk(row.id)),
      resolutions: [],
      checksum: "c",
      legacy: false,
    }),
    load_artifact_contents_by_id: { body: "# Payments\n\n## Refunds\n\nold text", checksum: "c" },
    get_active_worktree: null,
  });
});
afterEach(() => {
  cleanup();
  setStreamFileOpener(null);
});

function show(paths: string[], here?: string, shown?: string) {
  render(
    <EditsCard
      references={paths.map(reference)}
      at={AT}
      sessions={new EditSessionStore()}
      agents={[]}
      entries={[]}
      here={here}
      shown={shown}
      onShow={onShow}
      onDecided={onDecided}
    />,
  );
}
const press = (name: string | RegExp) => userEvent.click(screen.getByRole("button", { name }));

describe("the card of edits", () => {
  it("DCC-FR-UFFJ, DCC-FR-ALGV, DCC-FR-FVVS: a numbered row for each edit with its section, which opens the edit in the side", async () => {
    show([HLD]);
    const card = await screen.findByTestId("card-edits");
    expect(within(card).getByRole("heading")).toHaveTextContent("2 edits in HLD.md");
    const row = await within(card).findByRole("button", { name: /Edit h2/ });
    await waitFor(() => expect(row).toHaveTextContent("2Edit h2Refunds"));
    await userEvent.click(row);
    expect(onShow).toHaveBeenCalledWith({ kind: "document", path: HLD, hunkId: "h2" });
  });

  it("DCC-FR-FVVS: an edit that is decided in the document shows its result, and the title counts the others", async () => {
    show([HLD]);
    await screen.findByTestId("card-edits");
    proposals[HLD] = proposal(HLD, ["accepted", "pending"]);
    act(() => notePromptProposalChanged({ artifactId: HLD, proposal: proposals[HLD] }));
    expect(await screen.findByRole("heading", { name: "1 of 2 edits in HLD.md wait" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /Edit h1/ })).toHaveTextContent("Accepted");
  });

  it("DCC-FR-XVCS, DCC-FR-JRZT: edits of two documents are one card, and Accept all accepts each document and tells the agent one time", async () => {
    backend.answers.accept_prompt_change_hunks = ({ proposalId }: { proposalId: string }) => {
      const path = proposalId.slice(2);
      proposals[path] = proposal(path, proposals[path].ledger.map(() => "accepted"));
      return { proposal: proposals[path], resolved: true, stopped: null };
    };
    show([HLD, API]);
    expect(await screen.findByRole("heading", { name: "3 edits in 2 documents" })).toBeInTheDocument();
    await press("Accept all 3");
    await waitFor(() => expect(onDecided).toHaveBeenCalledOnce());
    expect(backend.calls("accept_prompt_change_hunks")).toMatchObject([
      { proposalId: `p-${HLD}`, hunkIds: ["h1", "h2"], decidedAt: AT },
      { proposalId: `p-${API}`, hunkIds: ["h1"], decidedAt: AT },
    ]);
    expect(await screen.findByTestId("card-edits-decided")).toHaveTextContent("Accepted 3 edits in HLD.md, API.md");
    expect(dispatched.mock.calls.map(([told]) => told.path)).toEqual([API]);
  });

  it("DCC-FR-FVVS: the mark stands on the edit in review of the document that shows, and on no other one", async () => {
    for (const path of [HLD, API]) setFocusedHunk(artifactReviewKey(path), "h1");
    show([HLD, API], undefined, API);
    const rows = await screen.findAllByRole("button", { name: /Edit h1/ });
    await waitFor(() => expect(rows.map((row) => row.hasAttribute("data-current"))).toEqual([false, true]));
  });

  it("DCC-FR-BVEL, DCC-FR-EICT: Undo takes the acceptance back, and a refused one says why", async () => {
    proposals[HLD] = proposal(HLD, ["accepted", "accepted"], { undoable: ["h1", "h2"] });
    backend.answers.undo_prompt_change_acceptance = () => Promise.reject("file_changed");
    show([HLD]);
    await screen.findByTestId("card-edits-decided");
    await press("Undo");
    expect(await screen.findByRole("alert")).toHaveTextContent("The file changed after that, so the edits cannot be taken back.");
    backend.answers.undo_prompt_change_acceptance = () => {
      proposals[HLD] = proposal(HLD, ["pending", "pending"]);
      return { proposal: proposals[HLD], resolved: false, stopped: null };
    };
    await press("Undo");
    expect(await screen.findByTestId("card-edits")).toHaveTextContent("2 edits in HLD.md");
    expect(backend.calls("undo_prompt_change_acceptance")[0]).toEqual({ proposalId: `p-${HLD}`, decidedAt: AT });
  });

  it("DDS-FR-DKNF: in the tab of the document the card has no link to it", async () => {
    show([HLD], HLD);
    await screen.findByTestId("card-edits");
    expect(screen.queryByRole("button", { name: "Open the document" })).toBeNull();
  });
});

describe("where the edits go", () => {
  it("DCC-FR-PSCY, PCR-FR-KDGK, PCR-FR-FGZQ, PCR-FR-PFLH: a card names the place of each document, follows it, and accepts there", async () => {
    let place = ON_MAIN;
    backend.answers.get_edit_destinations = ({ proposalId }: { proposalId: string }) => placesOf(proposalId === `p-${API}` ? STREAM : place);
    backend.answers.accept_prompt_change_hunks = ({ proposalId }: { proposalId: string }) => {
      const path = proposalId.slice(2);
      proposals[path] = proposal(path, proposals[path].ledger.map(() => "accepted"));
      return { proposal: proposals[path], resolved: true, stopped: null };
    };
    show([HLD, API]);
    const lines = async () => (await screen.findAllByTestId("edit-destination")).map((line) => line.querySelector("span")!.textContent);
    await waitFor(async () => expect(await lines()).toEqual(["Goes to main", "Goes to the stream docs-pass"]));
    // Each of these can move the place: a task started, a redirect, the choice of
    // another window, and another worktree.
    const moved: [() => void, typeof place, string][] = [
      [() => backend.emit("factory-changed"), AT_START, "Goes in with Refund API, when it starts"],
      [() => backend.emit("edit-redirect-changed"), STREAM, "Goes to the stream docs-pass"],
      [() => backend.emit("prompt-change-proposals-changed", { artifactId: HLD, proposal: proposals[HLD] }), ON_MAIN, "Goes to main"],
      [() => act(() => resetEditDestinations()), TASK, "Goes to the branch of Card form"],
    ];
    for (const [move, next, words] of moved) {
      place = next;
      move();
      await waitFor(async () => expect(await lines()).toEqual([words, "Goes to the stream docs-pass"]));
    }
    await press("Accept all 3");
    await waitFor(() => expect(backend.calls("accept_prompt_change_hunks").map((c) => c.destination)).toEqual([TASK.destination, STREAM.destination]));
    // The line goes with the last edit that waits.
    await screen.findByTestId("card-edits-decided");
    expect(screen.queryByTestId("edit-destination")).toBeNull();
  });

  it.each([
    ["the branch of a task, which opens there", TASK, "Accepted 2 edits in HLD.md, on Card form", true],
    ["a task that did not start", AT_START, "Accepted 2 edits in HLD.md, for the start of Refund API", false],
  ])("DCC-FR-PSCY: the quiet line names %s", async (_name, place, words, opens) => {
    const opener = vi.fn();
    setStreamFileOpener(opener);
    proposals[HLD] = proposal(HLD, ["accepted", "accepted"], { undoable: ["h1", "h2"], elsewhere: landed(place) });
    show([HLD]);
    expect(await screen.findByTestId("card-edits-decided")).toHaveTextContent(words);
    if (opens) await press(place.name);
    else expect(screen.queryByRole("button", { name: place.name })).toBeNull();
    expect(opener.mock.calls).toEqual(opens ? [[{ path: HLD, streamId: "s-task", name: "Card form", branch: "stream/card-form" }]] : []);
  });
});

describe("the documents of one comment", () => {
  const withEdits = (paths: string[]): Comment =>
    said("gerald", "Done.", 1, { attachments: paths.map((path) => ({ kind: "promptProposal", ...reference(path) })) as Comment["attachments"] });

  it("DSD-FR-UVLB: the pager is there for a comment with several documents", () => {
    expect(documentsWith([withEdits([HLD, API]), said("me", "ok", 0)], API).map((d) => d.path)).toEqual([HLD, API]);
    expect(documentsWith([withEdits([HLD, API]), withEdits([HLD])], HLD)).toEqual([]);
    expect([nextWaiting([0, 0, 2], 0), nextWaiting([1, 0, 0], 2), nextWaiting([0, 0], 0)]).toEqual([2, 0, null]);
  });

  it("DSD-FR-UVLB, DCC-FR-XVCS: the next document opens after the last edit of the shown one is decided", async () => {
    const show = vi.fn();
    render(<DocumentPager documents={[reference(HLD), reference(API)]} path={HLD} onShow={show} />);
    expect(screen.getByTestId("document-pager")).toHaveTextContent("1 of 2");
    await press("Next document");
    expect(show.mock.calls).toEqual([[API]]);
    show.mockClear();
    // Both readings are there.
    await waitFor(() => expect([HLD, API].map((path) => proposalsOf(path).length)).toEqual([1, 1]));
    const decide = (states: HunkState[]) => act(() => notePromptProposalChanged({ artifactId: HLD, proposal: proposal(HLD, states) }));
    decide(["accepted", "pending"]);
    expect(show).not.toHaveBeenCalled();
    decide(["accepted", "rejected"]);
    expect(show.mock.calls).toEqual([[API]]);
  });
});

describe("the words of a row", () => {
  it.each<[string, Partial<ProposalHunk>, string]>([
    ["the title of the agent", { title: "Refunds in parts" }, "Refunds in parts"],
    ["the first words of the new text", { title: null, after: "- **A refund** can be a part of the payment, up to 60 days" }, "A refund can be a part of the payment,…"],
    ["a removed text", { title: null, before: "Old rule.", after: null }, "Remove: Old rule."],
    ["a drawing with no title", { title: null, diagram: true }, "The drawing"],
  ])("DCC-FR-ALGV: %s", (_name, extra, title) => {
    expect(editTitle(hunk("h", extra))).toBe(title);
  });

  it("DCC-FR-ALGV, DCC-FR-UFFJ: the nearest heading above it, and the count of the steps of a drawing", () => {
    const text = "# One\n\ntext\n\n## `Two`\n\nmore";
    expect([sectionAt(text, 8), sectionAt(text, 14), sectionAt(text, 25), sectionAt("no heading", 5)]).toEqual(["One", "Two", "Two", null]);
    // The offsets are bytes: three letters of two bytes each stand before the second heading.
    expect(sectionAt("# One\n\n\u00e9\u00e9\u00e9\n\n## Two\n", 13)).toBe("One");
    expect(stepWords(hunk("h", { diagram: true, before: "```mermaid\nflowchart TD\n  A --> B\n```", after: "```mermaid\nflowchart TD\n  A --> B\n  B --> C\n```" }))).toMatch(/1 step new/);
    expect(stepWords(hunk("h"))).toBeNull();
  });
});
