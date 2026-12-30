/**
 * A plan proposal that changes only the open item, as a card in the discussion
 * of the issue view (`../../../specifications/ui/MPV-map-proposal-review.md`
 * MPV-FR-KHDK .. MPV-FR-YZIZ).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../../test/flowMocks")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../../test/flowMocks")).listen,
}));

import { resetLogBufferForTest } from "../../logging";
import { resetDiscussionColumns } from "../../state/discussionColumn";
import { resetToasts, visibleToasts } from "../../state/toasts";
import type { Discussion, MapPlanProposal, MapPlanRow } from "../../types";
import { callsOf } from "../../test/flowCanvasHarness";
import { clickItem, issueView, queryIssueView } from "../../test/flowFixtures";
import { emitEvent, resetListeners } from "../../test/flowMocks";
import { item, plan } from "../../test/flowPlanFixtures";
import { CONTEXT_ESTIMATE } from "../../test/invokeMocks";
import { AGENT, HUMAN, mapComment, mapThread, modifyRow, proposal, withRow } from "../../test/mapPlanFixtures";
import {
  clearLensStores,
  deliveryBackend,
  githubAnswer,
  githubSource,
  issueFacts,
  renderLens,
  settle,
  type DeliveryBackend,
} from "../../test/deliveryLensHarness";

const DOC = plan([item("issue-51", "task"), item("issue-53", "task")]);
const FIELDS = [
  { field: "status" as const, before: "Todo", after: "Ready" },
  { field: "labels" as const, before: [], after: ["hld"], added: ["hld"], removed: [] },
];
const own = (over: Partial<MapPlanRow> = {}) => modifyRow("r1", 51, "ISSUE-51", FIELDS, over);
const carries = (id: string, update?: { changed: number; added: number; withdrawn: number }) =>
  mapComment(id, AGENT, "I propose 2 changes.", {
    attachments: [{ kind: "mapPlanProposal", proposalId: "p1", ...(update ? { update } : {}) }],
  });

let b: DeliveryBackend;
let thread: Discussion;
let held: MapPlanProposal;

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetListeners();
  resetDiscussionColumns();
  b = deliveryBackend(DOC, githubAnswer(DOC, { tracker: [issueFacts("issue-51", 51), issueFacts("issue-53", 53)] }));
  held = proposal([own()], { discussionId: "a" });
  thread = mapThread("a", ["Is this ready?"], { lens: "delivery", kind: "item", id: "issue-51", label: "ISSUE-51" });
  b.on.list_map_discussions = () => [thread];
  b.on.list_map_plan_proposals = () => [held];
  b.on.resolve_comment_author_identity = () => HUMAN;
  b.on.estimate_discussion_context = () => CONTEXT_ESTIMATE;
  b.on.get_ready_effect = () => ({ status: "Ready", approves: true, startsRun: true });
  for (const cmd of ["list_project_agents", "list_agent_turns", "list_ai_api_catalogs"]) b.on[cmd] = () => [];
});

afterEach(() => {
  cleanup();
  clearLensStores();
});

/** Open the issue view with its discussion. */
async function open() {
  const r = await renderLens({ source: async () => githubSource() });
  await screen.findByTestId("flow-item-issue-51");
  await settle();
  clickItem("issue-51");
  await screen.findByTestId("map-issue-view");
  fireEvent.click(within(issueView()).getByRole("button", { name: /^Discussion/ }));
  await within(issueView()).findByTestId("issue-discussion-column");
  await settle();
  return r;
}
const card = () => within(issueView()).findByTestId("proposal-card");
const press = async (name: string) => fireEvent.click(within(await card()).getByRole("button", { name }));
/** The proposal after the decision, as the backend answers it. */
const answer = (cmd: string, over: Partial<MapPlanRow>) => {
  b.on[cmd] = () => (held = withRow(held, "r1", over));
};

describe("the proposal card (MPV-FR-KHDK, MPV-FR-YNYR, MPV-FR-EHQM)", () => {
  it("MPV-FR-KHDK, MIV-FR-ITSA: a proposal of the open item that arrives shows as a card and opens no sheet", async () => {
    await open();
    act(() => emitEvent("discussion-changed", { ...thread, comments: [...thread.comments, carries("c9")] }));
    const shown = await card();
    expect(shown).toHaveTextContent("change");
    expect(shown).toHaveTextContent("Todo");
    expect(shown).toHaveTextContent("+ hld");
    expect(await within(shown).findByText("Accept approves, and starts a run")).toBeInTheDocument();
    expect(within(issueView()).queryByTestId("map-plan-entry")).toBeNull();
    expect(screen.queryByTestId("pp-sheet")).toBeNull();
  });

  it("MPV-FR-KHDK: the newest comment shows the card, and an earlier one its summary row", async () => {
    thread = { ...thread, comments: [...thread.comments, carries("c1"), carries("c2", { changed: 1, added: 0, withdrawn: 0 })] };
    await open();
    await card();
    expect(within(issueView()).getAllByTestId("proposal-card")).toHaveLength(1);
    const [entry, ...more] = within(issueView()).getAllByTestId("map-plan-entry");
    expect(more).toHaveLength(0);
    expect(entry.compareDocumentPosition(await card()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("MPV-FR-KHDK: a proposal that also changes another item shows its summary row", async () => {
    held = { ...held, rows: [own(), modifyRow("r2", 53, "ISSUE-53", FIELDS)] };
    thread = { ...thread, comments: [...thread.comments, carries("c1")] };
    await open();
    expect(await within(issueView()).findByTestId("map-plan-entry")).toBeInTheDocument();
    expect(within(issueView()).queryByTestId("proposal-card")).toBeNull();
  });
});

describe("the decision on the card (MPV-FR-ROZD, MPV-FR-JNFH, MPV-FR-YZIZ)", () => {
  beforeEach(() => {
    thread = { ...thread, comments: [...thread.comments, carries("c1")] };
  });

  it.each([
    ["Accept", "github", "accept_map_plan_row", { state: "accepted", result: {} }, "Accepted", "Saving to GitHub…"],
    ["Reject", undefined, "reject_map_plan_row", { state: "rejected" }, "Rejected", "Saving to GitHub…"],
    ["Accept", "none", "accept_map_plan_row", { state: "accepted", result: {} }, "Accepted", "Saving…"],
  ] as const)("MPV-FR-EHQM, MPV-FR-ROZD: %s of a proposal with the source %s decides the rows, and the footer states it and takes the focus", async (name, source, cmd, over, word, saving) => {
    held = { ...held, source };
    let land!: () => void;
    b.on[cmd] = () => new Promise((resolve) => (land = () => resolve((held = withRow(held, "r1", over as never)))));
    await open();
    await press(name);
    expect(await card()).toHaveTextContent(saving);
    expect(within(await card()).queryByRole("button", { name })).toBeNull();
    await act(async () => land());
    await waitFor(async () => expect(within(await card()).getByRole("status")).toHaveTextContent(word));
    expect(callsOf(b, cmd)).toEqual([expect.objectContaining({ discussionId: "a", proposalId: "p1", rowKey: "r1" })]);
    expect((await card()).querySelector(".pp-card__foot")).toHaveFocus();
    expect(visibleToasts()).toEqual([]);
  });

  it("MPV-FR-JNFH: a row that failed names the fields that are not applied, and Retry applies them", async () => {
    answer("accept_map_plan_row", {
      state: "failed",
      error: { code: "partial_edit", message: "GitHub did not answer.", retryable: true },
      progress: { fieldsDone: ["labels"] },
    });
    answer("retry_map_plan_row", { state: "accepted", error: null, result: {} });
    await open();
    await press("Accept");
    const status = async () => within(await card()).getByRole("status");
    await waitFor(async () => expect(await status()).toHaveTextContent("Not applied: status. GitHub did not answer."));
    expect(await status()).toHaveTextContent("labels applied");
    expect(await status()).not.toHaveTextContent("Accepted");
    await press("Retry");
    await waitFor(async () => expect(await status()).toHaveTextContent("Accepted"));
  });

  it("MPV-FR-EHQM, MPV-FR-ROZD: a decision that is refused says why on the card alone, and can be made again", async () => {
    b.on.accept_map_plan_row = () => Promise.reject({ code: "row_decided", message: "The row was decided." });
    await open();
    await press("Accept");
    await waitFor(async () => expect(within(await card()).getByRole("status")).toHaveTextContent("The row was decided."));
    expect(within(await card()).getByRole("button", { name: "Accept" })).toBeEnabled();
    expect(visibleToasts()).toEqual([]);
  });

  it("MPV-FR-JNFH: a failure that a retry cannot get past offers no Retry", async () => {
    answer("accept_map_plan_row", { state: "failed", error: { code: "changed_on_tracker", message: "x", retryable: false } });
    await open();
    await press("Accept");
    await waitFor(async () => expect(await card()).toHaveTextContent("Not applied: status, labels."));
    expect(within(await card()).queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("MPV-FR-YZIZ: an accepted card says that the item is not approved, and why", async () => {
    answer("accept_map_plan_row", {
      state: "accepted",
      result: { approvalError: { code: "no_text", message: "The item has no text." } },
    });
    await open();
    await press("Accept");
    await waitFor(async () =>
      expect(await card()).toHaveTextContent("The item is not approved: The item has no text."),
    );
  });

  it("MPV-FR-EHQM: Review opens the review sheet, and the Map column shows the thread", async () => {
    const r = await open();
    await press("Review");
    await waitFor(() => expect(queryIssueView()).toBeNull());
    expect(r.store.snapshot().discussion).toMatchObject({ visible: true, threadId: "a" });
  });
});
