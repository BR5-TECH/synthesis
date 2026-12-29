/**
 * The queue proposal card (`FFL-factory-floor.md` FFL-FR-AQVJ, FFL-FR-ZZHR):
 * the plan revision that a decision names.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { resetLogBufferForTest } from "../../../logging";
import { resetToasts } from "../../../state/toasts";
import type { QueueProposal } from "../../../types";
import { STALE_CARD } from "./floorModel";
import { QueueProposalCard } from "./QueueProposalCard";

const PROPOSAL: QueueProposal = {
  id: "qp1",
  change: [{ kind: "add_edge", from: "t2", to: "t5" }],
  agentId: "a1",
  commentRef: "c2",
  planRevision: "rev-1",
  at: "2026-12-20T09:00:00Z",
};

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    switch (cmd) {
      case "append_log_records":
        return Promise.resolve();
      case "preview_queue_change":
        return Promise.resolve({ order: ["t2", "t5"], overlaps: [], addedOverlaps: [], removedOverlaps: [], approvalsReset: [] });
      case "decide_queue_proposal":
        return Promise.resolve({});
      default:
        return Promise.reject(new Error(`unexpected ${cmd}`));
    }
  });
});
afterEach(cleanup);

const card = (planRevision: string) => (
  <QueueProposalCard
    proposal={PROPOSAL}
    planRevision={planRevision}
    plan={null}
    label={(id) => id.toUpperCase()}
    surface="floor"
    onDiscuss={() => {}}
    onDecided={() => {}}
  />
);

describe("the plan revision of a decision", () => {
  it("FFL-FR-AQVJ, FOR-FR-UTFO: Confirm decides on the revision that the preview was made against", async () => {
    render(card("rev-1"));
    await userEvent.click(screen.getByRole("button", { name: "Accept" }));
    await screen.findByTestId("queue-proposal-preview");
    await userEvent.click(screen.getByRole("button", { name: "Confirm" }));
    await waitFor(() => expect(calls("decide_queue_proposal")).toEqual([{ proposalId: "qp1", decision: "accept", planRevision: "rev-1" }]));
  });

  it("FFL-FR-ZZHR, FOR-FR-UTFO: a new plan revision drops the shown preview and says the card is stale; nothing is decided", async () => {
    const view = render(card("rev-1"));
    await userEvent.click(screen.getByRole("button", { name: "Accept" }));
    await screen.findByTestId("queue-proposal-preview");
    view.rerender(card("rev-2"));
    expect(screen.queryByTestId("queue-proposal-preview")).toBeNull();
    expect(screen.queryByRole("button", { name: "Confirm" })).toBeNull();
    expect(within(screen.getByTestId("queue-proposal-qp1")).getByRole("alert")).toHaveTextContent(STALE_CARD);
    expect(calls("decide_queue_proposal")).toEqual([]);
  });

  it("FFL-FR-ZZHR: with no preview, a new revision changes nothing, and Reject sends the revision of now", async () => {
    const view = render(card("rev-1"));
    view.rerender(card("rev-2"));
    expect(screen.queryByRole("alert")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Reject…" }));
    expect(calls("decide_queue_proposal")).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    await waitFor(() => expect(calls("decide_queue_proposal")).toEqual([{ proposalId: "qp1", decision: "reject", planRevision: "rev-2" }]));
  });
});
