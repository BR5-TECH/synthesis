/**
 * GRU-FR-RVPW / GRU-FR-PVLA / GRU-FR-LRAK / GRU-FR-ROBY: the proof button of a
 * tab, and the proof overlay that it opens.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { invoke } from "@tauri-apps/api/core";

import { resetLogBufferForTest } from "../logging";
import { resetProofOverlayForTest } from "../state/proofOverlay";
import type { ProofStatus } from "../types";
import { ProofButton } from "./ProofButton";
import { ProofOverlayHost } from "./ProofOverlay";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const listeners = vi.hoisted(() => new Map<string, Set<(e: { payload: unknown }) => void>>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, handler: (e: { payload: unknown }) => void) => {
    const set = listeners.get(event) ?? new Set();
    set.add(handler);
    listeners.set(event, set);
    return () => set.delete(handler);
  }),
}));
const invoked = vi.mocked(invoke);

const PAGE = { html: "<p>Done</p>", size: 10, runId: "r1", runName: "Add login" };
const SAVED: ProofStatus = { state: "saved", draftId: "d1", runId: "r1" };

let status: ProofStatus;
let page: () => Promise<unknown>;

beforeEach(() => {
  resetLogBufferForTest();
  resetProofOverlayForTest();
  listeners.clear();
  status = SAVED;
  page = () => Promise.resolve(PAGE);
  invoked.mockReset();
  invoked.mockImplementation((command: string) => {
    if (command === "append_log_records") return Promise.resolve();
    if (command === "get_draft_proof_status") return Promise.resolve(status);
    if (command === "read_draft_proof") return page();
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
});
afterEach(cleanup);

const draw = () =>
  render(
    <>
      <ProofButton target={{ draftId: "d1" }} />
      <ProofOverlayHost />
    </>,
  );

const button = () => screen.findByRole("button", { name: "Proof of delivery" });
const reads = () => invoked.mock.calls.filter((c) => c[0] === "read_draft_proof");
const fire = (event: string) =>
  act(async () => {
    for (const handler of listeners.get(event) ?? []) handler({ payload: {} });
  });

describe("the proof button", () => {
  it.each([
    { state: "making" as const, label: "Making the proof", reason: "The proof of delivery is being made." },
    {
      state: "missing" as const,
      label: "Proof",
      reason: "The proof of delivery is missing. The proof turn reached its time limit.",
    },
    { state: "not_here" as const, label: "Proof", reason: "The proof of delivery is not yet on this machine." },
  ])("GRU-FR-RVPW: $state keeps the button focusable, with no action and its reason as the description", async (row) => {
    status = { state: row.state, draftId: "d1", error: "timed_out" };
    draw();
    const proof = await button();
    expect(proof).toHaveTextContent(row.label);
    expect(proof).toHaveAttribute("aria-disabled", "true");
    expect(proof).toHaveAccessibleDescription(row.reason);
    await userEvent.tab();
    expect(proof).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(reads()).toHaveLength(0);
  });

  it("GRU-FR-RVPW: with no proof the button is absent", async () => {
    status = { state: "none" };
    draw();
    await waitFor(() => expect(invoked).toHaveBeenCalledWith("get_draft_proof_status", { draftId: "d1" }));
    await act(async () => {});
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("GRU-FR-PVLA, GRU-FR-WPBK: a saved proof opens in the overlay under the name of its run, and Escape gives the focus back", async () => {
    draw();
    const proof = await button();
    expect(proof).not.toHaveAttribute("aria-disabled");
    await userEvent.click(proof);
    expect(reads()).toEqual([["read_draft_proof", { draftId: "d1" }]]);
    expect(await screen.findByRole("dialog", { name: "Proof of delivery · Add login" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(proof).toHaveFocus();
  });

  it("GRU-FR-PVLA: a refused read shows its reason beside the button and opens no overlay", async () => {
    page = () => Promise.reject("proof_not_here");
    draw();
    await userEvent.click(await button());
    expect(await screen.findByRole("alert")).toHaveTextContent("The proof is not yet on this machine.");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it.each(["graduation-run-changed", "drafts-changed", "synthesis-status-changed"])(
    "GRU-FR-LRAK: %s reads the state again, and the change is announced",
    async (event) => {
      status = { state: "making", draftId: "d1" };
      draw();
      await waitFor(async () => expect(await button()).toHaveTextContent("Making the proof"));
      // The first read is not announced.
      expect(screen.getByTestId("proof-announcement")).toBeEmptyDOMElement();
      status = SAVED;
      await fire(event);
      await waitFor(async () => expect(await button()).not.toHaveAttribute("aria-disabled"));
      expect(screen.getByTestId("proof-announcement")).toHaveTextContent("The proof of delivery is ready.");
    },
  );

  it("GRU-FR-ROBY: a page whose read ends after the button is gone opens no overlay", async () => {
    let finish: (value: unknown) => void = () => {};
    page = () => new Promise((resolve) => (finish = resolve));
    draw();
    await userEvent.click(await button());
    status = { state: "none" };
    await fire("drafts-changed");
    await waitFor(() => expect(screen.queryByRole("button")).toBeNull());
    await act(async () => finish(PAGE));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
