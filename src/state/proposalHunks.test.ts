// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import {
  ensureHunks,
  hunksOf,
  dropHunks,
  holdHunkReads,
  rereadHunks,
  resetProposalHunks,
  useProposalHunks,
} from "./proposalHunks";
import { hunkReading, proposalHunk } from "../test/draftDiscussionFixtures";
import type { ProposalHunks } from "../types";

const LOAD = "load_draft_change_proposal_hunks";

/** One pending read of the loader, settled by the test. */
interface Pending {
  resolve: (value: ProposalHunks) => void;
  reject: (reason: unknown) => void;
}

let pending: Pending[] = [];

const loads = () => invokeMock.mock.calls.filter((c) => c[0] === LOAD);

/** Let every promise already queued run. */
const flush = async () => {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
};

beforeEach(() => {
  resetProposalHunks();
  pending = [];
  invokeMock.mockReset();
  invokeMock.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === LOAD) {
      return new Promise<ProposalHunks>((resolve, reject) => {
        pending.push({ resolve, reject });
      });
    }
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});

afterEach(cleanup);

const two = () => hunkReading([proposalHunk("h1"), proposalHunk("h2")]);
const one = () => hunkReading([proposalHunk("h2")]);

describe("the changes a proposal holds", () => {
  it("DCR-FR-NRHK: a re-read keeps the last read changes until it answers", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    const first = hunksOf("p1");
    expect(first?.status).toBe("read");

    rereadHunks("p1");
    await flush();
    // The read has not answered, and the review still holds the last changes.
    expect(hunksOf("p1")).toBe(first);

    pending[1]!.resolve(one());
    await flush();
    const next = hunksOf("p1");
    expect(next?.status === "read" && next.hunks.hunks.map((h) => h.id)).toEqual(["h2"]);
  });

  it("DCR-FR-NRHK: a proposal that was never read shows the reading state", async () => {
    ensureHunks("p1");
    await flush();
    expect(hunksOf("p1")).toEqual({ status: "reading" });
  });

  it("DCR-FR-NRHK: an answer equal to what the review holds changes nothing", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    const first = hunksOf("p1");

    rereadHunks("p1");
    await flush();
    pending[1]!.resolve(two());
    await flush();
    expect(hunksOf("p1")).toBe(first);
  });

  it("DCR-FR-NRHK: a failed re-read leaves the changes of the last read", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    const first = hunksOf("p1");

    rereadHunks("p1");
    await flush();
    pending[1]!.reject(new Error("read failed"));
    await flush();
    expect(hunksOf("p1")).toBe(first);
  });

  it("DCR-FR-NRHK: a failed first read is reported as failed", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.reject(new Error("read failed"));
    await flush();
    expect(hunksOf("p1")?.status).toBe("failed");
  });

  it("DCR-FR-QMTZ: requests made while a read runs fold into one further read", async () => {
    ensureHunks("p1");
    await flush();
    rereadHunks("p1");
    rereadHunks("p1");
    rereadHunks("p1");
    await flush();
    // Only the running read has been issued.
    expect(loads()).toHaveLength(1);

    pending[0]!.resolve(two());
    await flush();
    // One further read, not three.
    expect(loads()).toHaveLength(2);

    pending[1]!.resolve(one());
    await flush();
    expect(loads()).toHaveLength(2);
    const reading = hunksOf("p1");
    expect(reading?.status === "read" && reading.hunks.hunks).toHaveLength(1);
  });

  it("DCR-FR-QMTZ: a request made with no read running starts one at once", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    rereadHunks("p1");
    await flush();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-QMTZ: reads of two proposals run side by side", async () => {
    ensureHunks("p1");
    ensureHunks("p2");
    await flush();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-33: an answer to a read issued before a reset is dropped", async () => {
    ensureHunks("p1");
    await flush();
    resetProposalHunks();
    pending[0]!.resolve(two());
    await flush();
    expect(hunksOf("p1")).toBeUndefined();
  });

  it("DCR-FR-33: a read after a reset is not held back by the one before it", async () => {
    ensureHunks("p1");
    await flush();
    resetProposalHunks();
    ensureHunks("p1");
    await flush();
    expect(loads()).toHaveLength(2);
    pending[0]!.resolve(two());
    pending[1]!.resolve(one());
    await flush();
    const reading = hunksOf("p1");
    expect(reading?.status === "read" && reading.hunks.hunks).toHaveLength(1);
  });

  it("DCR-FR-QMTZ: a read that was held is not made once the proposal is dropped", async () => {
    ensureHunks("p1");
    await flush();
    rereadHunks("p1");
    dropHunks("p1");
    pending[0]!.resolve(two());
    await flush();
    expect(loads()).toHaveLength(1);
  });

  it("DCR-FR-NRHK: the answer of a read that ran while the proposal was dropped is not kept", async () => {
    ensureHunks("p1");
    await flush();
    dropHunks("p1");
    pending[0]!.resolve(two());
    await flush();
    expect(hunksOf("p1")).toBeUndefined();
  });

  it("DCR-FR-NRHK: of the reads issued for one proposal, the answer of the last one is kept", async () => {
    ensureHunks("p1");
    await flush();
    rereadHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await waitFor(() => expect(pending).toHaveLength(2));
    pending[1]!.resolve(one());
    await flush();
    const reading = hunksOf("p1");
    expect(reading?.status === "read" && reading.hunks.hunks.map((h) => h.id)).toEqual(["h2"]);
  });

  it("DCR-FR-NRHK: a read that fails frees the proposal for the next one", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.reject(new Error("read failed"));
    await flush();
    rereadHunks("p1");
    await waitFor(() => expect(pending).toHaveLength(2));
    pending[1]!.resolve(one());
    await flush();
    expect(hunksOf("p1")?.status).toBe("read");
  });

  it("DCR-FR-NRHK, DCR-FR-QMTZ: a held read that fails after a good one leaves the good one", async () => {
    ensureHunks("p1");
    await flush();
    rereadHunks("p1");
    pending[0]!.resolve(two());
    await waitFor(() => expect(pending).toHaveLength(2));
    const good = hunksOf("p1");
    pending[1]!.reject(new Error("read failed"));
    await flush();
    expect(hunksOf("p1")).toBe(good);
    expect(good?.status).toBe("read");
  });

  it("DCR-FR-NRHK: an answer that differs only in where the changes land replaces the reading", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    const first = hunksOf("p1");
    rereadHunks("p1");
    await flush();
    const moved = two();
    moved.resolutions = moved.resolutions.map(() => ({ kind: "lost" }) as never);
    pending[1]!.resolve(moved);
    await flush();
    expect(hunksOf("p1")).not.toBe(first);
  });

  it("DCR-FR-NRHK: a subscriber is told nothing when the answer is equal, and never sees the reading state", async () => {
    const seen: string[] = [];
    const { result } = renderHook(() => {
      const reading = useProposalHunks("p1");
      seen.push(reading?.status ?? "none");
      return reading;
    });
    await waitFor(() => expect(pending).toHaveLength(1));
    pending[0]!.resolve(two());
    await waitFor(() => expect(result.current?.status).toBe("read"));
    const renders = seen.length;

    rereadHunks("p1");
    await waitFor(() => expect(pending).toHaveLength(2));
    pending[1]!.resolve(two());
    await flush();
    expect(seen.length).toBe(renders);
    expect(seen.slice(renders)).not.toContain("reading");
  });

  it("DCR-FR-QMTZ: a change proposal is read through the change command", async () => {
    invokeMock.mockImplementation((command: string) => {
      if (command === "append_log_records") return Promise.resolve();
      if (command === "load_change_edit_proposal_hunks") return Promise.resolve(two());
      return Promise.reject(new Error(`unexpected command ${command}`));
    });
    rereadHunks("c1", "change");
    await waitFor(() => expect(hunksOf("c1")?.status).toBe("read"));
    expect(invokeMock.mock.calls.some((c) => c[0] === "load_change_edit_proposal_hunks")).toBe(true);
  });

  it("DCR-FR-33, DCR-FR-QMTZ: a reset between a held request and the end of the running read starts no read", async () => {
    ensureHunks("p1");
    await flush();
    rereadHunks("p1");
    resetProposalHunks();
    pending[0]!.resolve(two());
    await flush();
    expect(loads()).toHaveLength(1);
  });

  it("DCR-FR-08: the hook reads the changes on first use", async () => {
    const { result } = renderHook(() => useProposalHunks("p1"));
    await flush();
    expect(result.current).toEqual({ status: "reading" });
    expect(loads()).toHaveLength(1);
  });

  it("DCR-FR-WBJL: re-reads asked for during a hold start no read, and the end of the hold makes one", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    const release = holdHunkReads("p1");
    rereadHunks("p1");
    rereadHunks("p1");
    await flush();
    expect(loads()).toHaveLength(1);
    release(false);
    await waitFor(() => expect(pending).toHaveLength(2));
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-WBJL: a hold with no re-read asked for makes no read unless it is told to", async () => {
    ensureHunks("p1");
    await flush();
    pending[0]!.resolve(two());
    await flush();
    holdHunkReads("p1")(false);
    await flush();
    expect(loads()).toHaveLength(1);
    holdHunkReads("p1")(true);
    await flush();
    expect(loads()).toHaveLength(2);
  });

  it("DCR-FR-WBJL: a hold that ends while a read runs leaves one read after it", async () => {
    ensureHunks("p1");
    await flush();
    const release = holdHunkReads("p1");
    release(true);
    await flush();
    // The first read still runs, so the held request waits for it.
    expect(loads()).toHaveLength(1);
    pending[0]!.resolve(two());
    await waitFor(() => expect(pending).toHaveLength(2));
  });

  it("DCR-FR-WBJL: a hold does not stop the first read of a proposal", async () => {
    holdHunkReads("p1");
    ensureHunks("p1");
    await flush();
    expect(loads()).toHaveLength(1);
  });
});
