/** The card of a focus proposal (`FFL-factory-floor.md` FFL-FR-NFED). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));

import { resetLogBufferForTest } from "../../../logging";
import { resetToasts } from "../../../state/toasts";
import { FocusProposalCard } from "./FocusProposalCard";

const calls = () => invokeMock.mock.calls.filter((c) => c[0] === "decide_focus_proposal").map((c) => c[1]);

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "append_log_records" || cmd === "decide_focus_proposal" ? Promise.resolve({}) : Promise.reject(new Error(`unexpected ${cmd}`)),
  );
});
afterEach(cleanup);

it("FFL-FR-NFED, DCC-FR-FMRI: Reject asks why first, and the reason goes with the decision", async () => {
  const onDecided = vi.fn();
  const proposal = { id: "fp1", text: "Ship it", itemIds: [], agentId: "a1", commentRef: "c1", at: "2026-12-20T09:00:00Z" };
  render(<FocusProposalCard proposal={proposal} label={(id) => id} onDecided={onDecided} />);
  await userEvent.click(screen.getByRole("button", { name: "Reject…" }));
  expect(calls()).toEqual([]);
  await userEvent.type(screen.getByRole("textbox", { name: "Why?" }), "Too early.");
  await userEvent.click(screen.getByRole("button", { name: "Reject" }));
  await waitFor(() => expect(onDecided).toHaveBeenCalledOnce());
  expect(calls()).toEqual([{ proposalId: "fp1", decision: "reject", decidedAt: { reason: "Too early." } }]);
});
