/**
 * An accept in the document at another place than the active worktree
 * (`PCR-prompt-change-review.md` PCR-FR-KDGK to PCR-FR-XKKQ). The accept in the
 * active worktree has its tests in `Editor.promptProposal.test.tsx`.
 */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("./TaskDiscussion/decisionDispatch", () => ({ dispatchDecision: async () => {} }));

import { Editor } from "./Editor";
import { EditRedirectHost } from "./EditRedirect";
import { resetLogBufferForTest } from "../logging";
import { resetEditDestinationsForTest } from "../state/editDestinations";
import { EditSessionStore } from "../state/editSessions";
import { resetMainBranchWriteForTest } from "../state/mainBranchWrite";
import { notePromptProposalChanged, resetPromptProposals } from "../state/promptProposals";
import { resetProposalHunks } from "../state/proposalHunks";
import { setStreamFileOpener } from "../state/streamFiles";
import { resetTaskDiscussions } from "../state/taskDiscussion";
import { AT_START, landed, ON_WORK, placesOf, TASK } from "../test/editDestinationFixtures";
import { otherCommand } from "../test/invokeMocks";
import { ARTIFACT, CURRENT, proposal } from "../test/promptProposalFixtures";
import type { DestinationOption, PromptChangeProposal, ProposalHunk } from "../types";

const HUNK: ProposalHunk = {
  id: "h1",
  kind: "replace",
  revision: 0,
  before: "The original line.",
  after: "A better line.",
  anchor: { lead: "# Review\n\n", trail: "", hint_start: 10, hint_end: 28 },
};
const LISTS = new Set(["list_comment_threads", "list_discussions", "list_agent_turns", "list_recoverable_agent_turn_failures", "list_personal_agents", "list_project_agents"]);

let held: PromptChangeProposal;
let place: DestinationOption;
let refusal: string | null;
let sessions: EditSessionStore;
const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const decided = () => ({ proposal: held, resolved: held.state !== "pending", originKind: "artifact_comment" });

beforeEach(() => {
  resetLogBufferForTest();
  resetMainBranchWriteForTest();
  resetEditDestinationsForTest();
  resetPromptProposals();
  resetProposalHunks();
  resetTaskDiscussions();
  held = proposal();
  place = TASK;
  refusal = null;
  sessions = new EditSessionStore();
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (LISTS.has(cmd)) return [];
    switch (cmd) {
      case "load_artifact_contents_by_id":
        return { body: CURRENT, checksum: "ck-1" };
      case "list_prompt_change_proposals":
        return [held];
      case "load_prompt_change_proposal_hunks":
        return { hunks: [HUNK], resolutions: [], checksum: "hk-1", legacy: false };
      case "get_edit_destinations":
        return placesOf(place, [TASK, AT_START, ON_WORK]);
      case "accept_prompt_change_hunk":
      case "accept_prompt_change_hunks": {
        if (refusal) throw refusal;
        const at = landed(place);
        held = proposal({ state: "accepted", counts: { pending: 0, accepted: 1, rejected: 0, discussing: 0, withdrawn: 0 }, ledger: [{ ...held.ledger[0], state: "accepted", landedAt: at }], undoable: ["h1"], elsewhere: at });
        return decided();
      }
      case "undo_prompt_change_acceptance":
        held = proposal();
        return decided();
      case "load_app_preferences":
        return {};
      default:
        return otherCommand(cmd);
    }
  });
});
afterEach(() => {
  cleanup();
  setStreamFileOpener(null);
});

async function review() {
  render(
    <>
      <Editor artifactId={ARTIFACT} artifactName="review.md" sessions={sessions} showComments={false} showActions={false} />
      <EditRedirectHost />
    </>,
  );
  return screen.findByRole("region", { name: "Proposed edits" });
}
const accept = async (bar: HTMLElement) => fireEvent.click(await within(bar).findByRole("button", { name: /^Accept/ }));

it("PCR-FR-KDGK, PCR-FR-AXPW, PCR-FR-ZSVJ: an accept on the branch of a task leaves the document and its session, and the foot says where the edit is, with Open and Undo", async () => {
  const opener = vi.fn();
  setStreamFileOpener(opener);
  const bar = await review();
  expect(await within(bar).findByTestId("edit-destination")).toHaveTextContent("Goes to the branch of Card form");
  const before = calls("load_artifact_contents_by_id").length;
  await accept(bar);
  const foot = await screen.findByTestId("accepted-edits");
  expect(foot).toHaveTextContent("1 edit accepted on Card form");
  expect(calls("accept_prompt_change_hunks")).toMatchObject([{ destination: TASK.destination, hunkIds: ["h1"] }]);
  expect(calls("load_artifact_contents_by_id")).toHaveLength(before);
  expect(calls("save_artifact_contents")).toEqual([]);
  expect(sessions.get(ARTIFACT)?.quiesced).toBeFalsy();
  expect(document.querySelector(".ProseMirror")).toHaveTextContent("The original line.");
  fireEvent.click(within(foot).getByRole("button", { name: "Open" }));
  expect(opener.mock.calls).toEqual([[{ path: ARTIFACT, streamId: "s-task", name: "Card form", branch: "stream/card-form" }]]);
  fireEvent.click(within(foot).getByRole("button", { name: "Undo" }));
  expect(await screen.findByRole("region", { name: "Proposed edits" })).toBeInTheDocument();
});

it("PCR-FR-ZSVJ, PCR-FR-LAGZ: an accept at another place, and its undo on another surface, leave an unsaved text alone", async () => {
  const bar = await review();
  act(() => sessions.update(ARTIFACT, { dirty: true }));
  const asked = vi.spyOn(sessions, "raiseWrittenElsewhere").mockResolvedValue();
  const reset = vi.spyOn(sessions, "resetRestored");
  await accept(bar);
  await screen.findByTestId("accepted-edits");
  held = proposal();
  act(() => notePromptProposalChanged({ artifactId: ARTIFACT, proposal: held }));
  await screen.findByRole("region", { name: "Proposed edits" });
  expect(asked).not.toHaveBeenCalled();
  expect(reset).not.toHaveBeenCalled();
  expect(sessions.get(ARTIFACT)?.dirty).toBe(true);
});

it("PCR-FR-ZSVJ, PCR-FR-KDGK: an edit that goes in with a task has no Open", async () => {
  place = AT_START;
  await accept(await review());
  const foot = await screen.findByTestId("accepted-edits");
  expect(foot).toHaveTextContent("1 edit goes in with Refund API, when it starts");
  expect(within(foot).queryByRole("button", { name: "Open" })).toBeNull();
});

it("PCR-FR-XKKQ: a text that is not on that branch says so, and Change… is there", async () => {
  refusal = "anchor_lost";
  const bar = await review();
  await accept(bar);
  await waitFor(() => expect(document.body).toHaveTextContent(/is not on that branch/));
  expect(within(screen.getByRole("region", { name: "Proposed edits" })).getByRole("button", { name: "Change…" })).toBeEnabled();
});
