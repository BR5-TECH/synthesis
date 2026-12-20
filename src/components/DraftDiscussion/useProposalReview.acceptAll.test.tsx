/**
 * Accept the rest of a kind that has no batch operation, which decides the changes
 * one by one, reads the proposal's changes once (DCR-FR-WBJL), and a single
 * decision reads them once (DCR-FR-WBJL, DCR-FR-QMTZ). The batch of a kind
 * that has one is in `useProposalReview.batch.test.tsx`.
 */
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { CandidateBufferStore } from "../../state/candidateBuffers";
import { resetDraftDiscussions } from "../../state/draftDiscussion";
import { rereadHunks, resetProposalHunks } from "../../state/proposalHunks";
import {
  hunkReading,
  proposalHunk,
  proposalOf,
} from "../../test/draftDiscussionFixtures";
import { useProposalReview, type ProposalReviewKind } from "./useProposalReview";

const LOAD = "load_draft_change_proposal_hunks";
const COUNT = 100;

const loads = () => invokeMock.mock.calls.filter((c) => c[0] === LOAD);
/** The decisions are many, so a slow runner gets room to finish them. */
const SLOW = { timeout: 20_000 };
/** Let every read that is still to start, start, and every answer arrive. */
const idle = () => act(async () => new Promise<void>((resolve) => setTimeout(resolve, 0)));

function setup(
  refuseAt: number | null = null,
  onDecided: (proposalId: string) => void = () => {},
) {
  const buffers = new CandidateBufferStore({
    save: () => Promise.reject(new Error("no write expected")),
    staleError: "candidate_stale",
  });
  const accepted: string[] = [];
  const kind: ProposalReviewKind<ReturnType<typeof proposalOf>> = {
    source: "draft",
    reviewKey: "d1",
    buffers,
    noun: "draft",
    decide: vi.fn(async (proposal, hunkId) => {
      if (refuseAt !== null && accepted.length === refuseAt) return false;
      accepted.push(hunkId);
      // The backend reports each decision, and a store reads again on it.
      onDecided(proposal.id);
      return true;
    }),
    decline: vi.fn(async () => {}),
    message: (error) => error,
  };
  const proposal = proposalOf(Array.from({ length: COUNT }, () => "pending" as const));
  const hook = renderHook(() =>
    useProposalReview({
      kind,
      proposal,
      locked: false,
      viewingVersion: false,
      onDiscussHunk: vi.fn(),
    }),
  );
  return { hook, kind, accepted };
}

const bar = (review: ReturnType<typeof useProposalReview>) =>
  (review?.bar as ReactElement<{ onAcceptAll: () => void }>).props;

afterEach(cleanup);

beforeEach(() => {
  resetProposalHunks();
  resetDraftDiscussions();
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === LOAD) {
      return Promise.resolve(
        hunkReading(Array.from({ length: COUNT }, (_, at) => proposalHunk(`h${at + 1}`))),
      );
    }
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("Accept the rest of a proposal with many changes, one by one", () => {
  it("DCR-FR-CXZG, DCR-FR-WBJL: decides every change and reads the changes once after the last", async () => {
    const { hook, kind, accepted } = setup();
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    expect(loads()).toHaveLength(1);

    await act(async () => {
      bar(hook.result.current).onAcceptAll();
      await waitFor(() => expect(accepted).toHaveLength(COUNT), SLOW);
    });

    expect(kind.decide).toHaveBeenCalledTimes(COUNT);
    expect(accepted[0]).toBe("h1");
    expect(accepted[COUNT - 1]).toBe(`h${COUNT}`);
    // One read when the review opened, and one after the last decision.
    await idle();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-CXZG, DCR-FR-WBJL: stops at the first refusal and still reads once", async () => {
    const { hook, kind, accepted } = setup(3);
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => {
      bar(hook.result.current).onAcceptAll();
      await waitFor(() => expect(kind.decide).toHaveBeenCalledTimes(4));
    });

    expect(accepted).toEqual(["h1", "h2", "h3"]);
    await idle();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-WBJL: a refusal of the first change decided nothing, so nothing is read again", async () => {
    const { hook, kind } = setup(0);
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => {
      bar(hook.result.current).onAcceptAll();
      await waitFor(() => expect(kind.decide).toHaveBeenCalledTimes(1));
    });

    await idle();
    expect(loads()).toHaveLength(1);
  });

  it("DCR-FR-WBJL: one Accept reads the changes once", async () => {
    const { hook, accepted } = setup();
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => {
      hook.result.current?.onAccept("h5");
      await waitFor(() => expect(accepted).toEqual(["h5"]));
    });

    await idle();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-WBJL: one Reject reads the changes once", async () => {
    const { hook, kind } = setup();
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => {
      hook.result.current?.onReject("h5");
      await waitFor(() => expect(kind.decide).toHaveBeenCalledTimes(1));
    });

    await idle();
    expect(kind.decide).toHaveBeenCalledWith(expect.anything(), "h5", "reject");
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-WBJL: the events of the decisions of Accept the rest start no read, whatever their number", async () => {
    // Each decision is reported at once, as the backend does, and the store
    // reads again on every report.
    const { hook, accepted } = setup(null, (id) => rereadHunks(id));
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => {
      bar(hook.result.current).onAcceptAll();
      await waitFor(() => expect(accepted).toHaveLength(COUNT), SLOW);
    });

    await idle();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-WBJL: a decision of Accept the rest that throws ends the hold and reads once", async () => {
    const { hook, kind } = setup();
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    let decided = 0;
    vi.mocked(kind.decide).mockImplementation(async () => {
      decided += 1;
      if (decided === 3) throw new Error("write failed");
      return true;
    });

    await act(async () => {
      bar(hook.result.current).onAcceptAll();
      await waitFor(() => expect(decided).toBe(3));
    });

    await idle();
    expect(loads()).toHaveLength(2);
    // The hold has ended, so a later read starts at once.
    await act(async () => rereadHunks("p1"));
    await idle();
    expect(loads()).toHaveLength(3);
  });

  it("DCR-FR-WBJL: an Accept the rest with nothing to decide reads nothing", async () => {
    const { hook, kind } = setup();
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    // A proposal whose changes are all decided offers nothing to accept.
    const none = proposalOf(Array.from({ length: COUNT }, () => "accepted" as const));
    const view = renderHook(() =>
      useProposalReview({
        kind,
        proposal: none,
        locked: false,
        viewingVersion: false,
        onDiscussHunk: vi.fn(),
      }),
    );
    await act(async () => {
      bar(view.result.current).onAcceptAll();
    });
    await idle();
    expect(kind.decide).not.toHaveBeenCalled();
    expect(loads()).toHaveLength(1);
  });

  it("DCR-FR-NRHK: the review keeps its changes while the read after a decision runs", async () => {
    const { hook, accepted } = setup();
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    // From now on the loader answers only when the test says so.
    let answer: (() => void) | undefined;
    invokeMock.mockImplementation((command: string) => {
      if (command === "append_log_records") return Promise.resolve();
      if (command === LOAD) {
        return new Promise((resolve) => {
          answer = () =>
            resolve(
              hunkReading(
                Array.from({ length: COUNT - 1 }, (_, at) => proposalHunk(`h${at + 2}`)),
              ),
            );
        });
      }
      return Promise.reject(new Error(`unexpected command ${command}`));
    });

    await act(async () => {
      hook.result.current?.onAccept("h1");
      await waitFor(() => expect(accepted).toEqual(["h1"]));
    });
    await waitFor(() => expect(loads()).toHaveLength(2));
    // The read has not answered, and the review still draws every change.
    expect(hook.result.current?.hunks).toHaveLength(COUNT);

    await act(async () => answer?.());
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT - 1));
  });
});
