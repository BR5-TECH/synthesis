/** The reject form (`INB-decision-inbox.md` INB-FR-CUIJ, INB-FR-CEUV, INB-FR-DXLC). */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.reject(new Error("not used")) }));

import { RejectReason, toggleReason } from "./RejectReason";

afterEach(cleanup);

const field = () => screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Why?" });

function show(busy = false) {
  const [onReject, onCancel] = [vi.fn(), vi.fn()];
  render(<RejectReason effect="This archives 1 task." busy={busy} onReject={onReject} onCancel={onCancel} />);
  return { onReject, onCancel };
}

describe("the reject form", () => {
  it.each([
    ["an empty field", "", "Not now", "Not now. "],
    ["a text of the author", "We ship on Monday.", "Not now", "Not now. We ship on Monday."],
    ["a second activation", "Not now. We ship on Monday.", "Not now", "We ship on Monday."],
    ["another reason", "Not now. ", "Not needed", "Not needed. Not now. "],
  ])("INB-FR-DXLC: a common reason with %s", (_, before, reason, after) => {
    expect(toggleReason(before, reason)).toBe(after);
  });

  it("INB-FR-CUIJ, INB-FR-CEUV: the field has the focus and says why a reason helps, and an empty one is enough", async () => {
    const { onReject } = show();
    expect(field()).toHaveFocus();
    expect(field().placeholder).toBe("Optional. Gerald learns from your reason and proposes better work.");
    expect(screen.getByText("This archives 1 task.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Reject" }));
    expect(onReject).toHaveBeenCalledExactlyOnceWith("");
  });

  it("INB-FR-DXLC, INB-FR-CUIJ: one click gives a reason, and the keys reject and cancel", async () => {
    const { onReject, onCancel } = show();
    await userEvent.click(screen.getByRole("button", { name: "Already done" }));
    expect(screen.getByRole("button", { name: "Already done" })).toHaveAttribute("aria-pressed", "true");
    await userEvent.keyboard("See #296.");
    expect(field()).toHaveValue("Already done. See #296.");
    fireEvent.keyDown(field(), { key: "Enter" });
    expect(onReject).not.toHaveBeenCalled();
    fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
    expect(onReject).toHaveBeenCalledExactlyOnceWith("Already done. See #296.");
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("INB-FR-REOX: a form that works takes no second act", () => {
    const { onReject, onCancel } = show(true);
    fireEvent.keyDown(field(), { key: "Enter", metaKey: true });
    fireEvent.keyDown(field(), { key: "Escape" });
    expect(screen.getByRole("button", { name: "Rejecting…" })).toBeDisabled();
    expect([onReject.mock.calls, onCancel.mock.calls]).toEqual([[], []]);
  });
});
