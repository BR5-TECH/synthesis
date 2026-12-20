/**
 * Accept the rest is one batch call for a kind that has one (DCR-FR-CXZG,
 * DCR-FR-WBJL): one call with every undecided change in order, one read of the
 * changes after it, and a stop that the review states and moves to.
 */
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import type { BatchStop, HunkState } from "../../types";
import { resetLogBufferForTest } from "../../logging";
import { CandidateBufferStore, hunkKey } from "../../state/candidateBuffers";
import { resetDraftDiscussions } from "../../state/draftDiscussion";
import { rereadHunks, resetProposalHunks } from "../../state/proposalHunks";
import { hunkReading, proposalHunk, proposalOf } from "../../test/draftDiscussionFixtures";
import { useProposalReview, type ProposalReviewKind } from "./useProposalReview";

const LOAD = "load_draft_change_proposal_hunks";
const COUNT = 155;

const loads = () => invokeMock.mock.calls.filter((c) => c[0] === LOAD);
/** Let every read that is still to start, start, and every answer arrive. */
const idle = () => act(async () => new Promise<void>((resolve) => setTimeout(resolve, 0)));

type Answer = BatchStop | undefined | null;

function setup(
  answer: (ids: string[]) => Promise<Answer>,
  save: () => Promise<{ checksum: string }> = () => Promise.reject(new Error("no write expected")),
  states: HunkState[] = Array.from({ length: COUNT }, () => "pending" as const),
) {
  const buffers = new CandidateBufferStore({ save, staleError: "candidate_stale" });
  const kind: ProposalReviewKind<ReturnType<typeof proposalOf>> = {
    source: "draft",
    reviewKey: "d1",
    buffers,
    noun: "draft",
    decide: vi.fn(async () => true),
    acceptMany: vi.fn(async (_proposal, ids: string[]) => answer(ids)),
    decline: vi.fn(async () => {}),
    message: (error) => `said: ${error}`,
  };
  const proposal = proposalOf(states);
  const hook = renderHook(() =>
    useProposalReview({
      kind,
      proposal,
      locked: false,
      viewingVersion: false,
      onDiscussHunk: vi.fn(),
    }),
  );
  return { hook, kind, buffers };
}

type BarProps = { onAcceptAll: () => void; error: string | null; busy: boolean };
const bar = (review: ReturnType<typeof useProposalReview>) =>
  (review?.bar as ReactElement<BarProps>).props;

const ids = (count: number) => Array.from({ length: count }, (_, at) => `h${at + 1}`);

afterEach(cleanup);

beforeEach(() => {
  resetLogBufferForTest();
  resetProposalHunks();
  resetDraftDiscussions();
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === LOAD) {
      return Promise.resolve(hunkReading(ids(COUNT).map((id) => proposalHunk(id))));
    }
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

describe("Accept the rest as one batch (DCR-FR-CXZG)", () => {
  it("DCR-FR-CXZG, DCR-FR-WBJL: makes one call with every undecided change in order and reads once after it", async () => {
    const { hook, kind } = setup(async () => undefined);
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    expect(loads()).toHaveLength(1);

    await act(async () => bar(hook.result.current).onAcceptAll());
    await waitFor(() => expect(kind.acceptMany).toHaveBeenCalledTimes(1));

    expect(vi.mocked(kind.acceptMany!).mock.calls[0][1]).toEqual(ids(COUNT));
    expect(kind.decide).not.toHaveBeenCalled();
    await idle();
    expect(loads()).toHaveLength(2);
    expect(bar(hook.result.current).error).toBeNull();
    expect(bar(hook.result.current).busy).toBe(false);
  });

  it("DCR-FR-CXZG, DCR-FR-16: a batch that stops states the refusal and moves the review to that change", async () => {
    const { hook } = setup(async () => ({ hunkId: "h4", error: "anchor_lost" }));
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => bar(hook.result.current).onAcceptAll());

    await waitFor(() => expect(bar(hook.result.current).error).toBe("said: anchor_lost"));
    expect(hook.result.current?.focused).toBe("h4");
    await idle();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-16, DCR-FR-WBJL: a batch refused whole states the refusal and reads nothing again", async () => {
    const { hook } = setup(() => Promise.reject(new Error("anchor_lost")));
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => bar(hook.result.current).onAcceptAll());

    await waitFor(() =>
      expect(bar(hook.result.current).error).toBe("said: Error: anchor_lost"),
    );
    await idle();
    expect(loads()).toHaveLength(1);
    expect(bar(hook.result.current).busy).toBe(false);
  });

  it("DCR-FR-WBJL: a batch that decided nothing (a cancel) says nothing and reads nothing", async () => {
    const { hook } = setup(async () => null);
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => bar(hook.result.current).onAcceptAll());

    await idle();
    expect(loads()).toHaveLength(1);
    expect(bar(hook.result.current).error).toBeNull();
  });

  it("DCR-FR-WBJL: the event of the batch, while the call runs, starts no read of its own", async () => {
    let finish: (() => void) | undefined;
    const { hook } = setup(
      () =>
        new Promise<Answer>((resolve) => {
          // The backend reports the decision before the call answers.
          rereadHunks("p1");
          finish = () => resolve(undefined);
        }),
    );
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));

    await act(async () => bar(hook.result.current).onAcceptAll());
    await waitFor(() => expect(finish).toBeDefined());
    await idle();
    expect(loads()).toHaveLength(1);

    await act(async () => finish?.());
    await idle();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-CXZG: Accept the rest names only the undecided changes, held ones included, in proposal order", async () => {
    // The author rejected two changes and held one for discussion; one is
    // accepted already and the agent withdrew one.
    const states: HunkState[] = [
      "rejected",
      "pending",
      "accepted",
      "discussing",
      "withdrawn",
      "rejected",
      "pending",
      ...Array.from({ length: COUNT - 7 }, () => "accepted" as const),
    ];
    const { hook, kind } = setup(async () => undefined, undefined, states);
    // The withdrawn change is hidden from the review (DCR-FR-OZVU).
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT - 1));

    await act(async () => bar(hook.result.current).onAcceptAll());

    await waitFor(() => expect(kind.acceptMany).toHaveBeenCalledTimes(1));
    expect(vi.mocked(kind.acceptMany!).mock.calls[0][1]).toEqual(["h2", "h4", "h7"]);
    expect(kind.decide).not.toHaveBeenCalled();
    expect(bar(hook.result.current).error).toBeNull();
  });

  it("DCR-FR-26, DCR-FR-CXZG: an edit that cannot be written ends the batch before its change", async () => {
    const { hook, kind, buffers } = setup(async () => undefined);
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    // The author rewrote the third change, and its write fails.
    const key = hunkKey("p1", "h3");
    buffers.adopt(key, "proposed", "sum");
    buffers.edit(key, "rewritten");

    await act(async () => bar(hook.result.current).onAcceptAll());

    await waitFor(() => expect(kind.acceptMany).toHaveBeenCalledTimes(1));
    expect(vi.mocked(kind.acceptMany!).mock.calls[0][1]).toEqual(["h1", "h2"]);
    await waitFor(() =>
      expect(bar(hook.result.current).error).toBe(
        "Your rewrite of this edit could not be written, so it has not been decided.",
      ),
    );
    expect(hook.result.current?.focused).toBe("h3");
  });

  it("DCR-FR-26, DCR-FR-25: a rewritten change is written before the batch, and the batch keeps only the stopped change's edit", async () => {
    const order: string[] = [];
    const { hook, kind, buffers } = setup(
      async () => {
        order.push("batch");
        return { hunkId: "h4", error: "anchor_lost" };
      },
      async () => {
        order.push("save");
        return { checksum: "next" };
      },
    );
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    for (const hunkId of ["h2", "h4"]) {
      buffers.adopt(hunkKey("p1", hunkId), "proposed", "sum");
      buffers.edit(hunkKey("p1", hunkId), "rewritten");
    }

    await act(async () => bar(hook.result.current).onAcceptAll());

    await waitFor(() => expect(kind.acceptMany).toHaveBeenCalledTimes(1));
    expect(vi.mocked(kind.acceptMany!).mock.calls[0][1]).toEqual(ids(COUNT));
    expect(order).toEqual(["save", "save", "batch"]);
    await waitFor(() => expect(bar(hook.result.current).error).toBe("said: anchor_lost"));
    // The accepted change has nothing left to edit; the stopped one keeps its edit.
    expect(buffers.get(hunkKey("p1", "h2"))).toBeUndefined();
    expect(buffers.get(hunkKey("p1", "h4"))?.text).toBe("rewritten");
  });

  it("DCR-FR-26: an edit that cannot be written on the first change decides nothing", async () => {
    const { hook, kind, buffers } = setup(async () => undefined);
    await waitFor(() => expect(hook.result.current?.hunks).toHaveLength(COUNT));
    const key = hunkKey("p1", "h1");
    buffers.adopt(key, "proposed", "sum");
    buffers.edit(key, "rewritten");

    await act(async () => bar(hook.result.current).onAcceptAll());

    await waitFor(() =>
      expect(bar(hook.result.current).error).toBe(
        "Your rewrite of this edit could not be written, so it has not been decided.",
      ),
    );
    expect(kind.acceptMany).not.toHaveBeenCalled();
    await idle();
    expect(loads()).toHaveLength(1);
  });
});
