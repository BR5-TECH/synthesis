/**
 * The New worktree dialog is a modal overlay (WTS-FR-05, SNV-FR-56): it is
 * named modal, Escape dismisses it like Cancel, Tab stays inside it, and the
 * dismissal returns focus to the chrome, not to the dropdown.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { WorktreeSelector, type SwitchOutcome } from "./WorktreeSelector";
import type { WorktreeContext } from "../types";
import { resetLogBufferForTest } from "../logging";
import { otherCommand } from "../test/invokeMocks";
import { ACTIVE, defaultWorktreeContext } from "../test/worktreeFixtures";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
}));

let context: WorktreeContext;

beforeEach(() => {
  resetLogBufferForTest();
  context = defaultWorktreeContext();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "list_worktrees_and_branches") return Promise.resolve(context);
    if (cmd === "propose_worktree_path") return Promise.resolve("/dev/acme-platform-x");
    return otherCommand(cmd);
  });
});

afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

async function openDialog() {
  const onSwitch = vi.fn(async () => ({ ok: true }) as SwitchOutcome);
  render(<WorktreeSelector active={ACTIVE} onSwitch={onSwitch} />);
  await userEvent.click(screen.getByTestId("worktree-selector"));
  await screen.findByTestId("worktree-group");
  await userEvent.click(screen.getByTestId("worktree-new"));
  return screen.findByRole("dialog", { name: "New worktree" });
}

describe("the New worktree dialog is modal (WTS-FR-05)", () => {
  it("WTS-FR-05, SNV-FR-56: the dialog is modal and the Branch field has the focus", async () => {
    const dialog = await openDialog();
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(screen.getByLabelText("Branch")).toHaveFocus();
  });

  it("WTS-FR-05: Escape dismisses the dialog and focus goes back to the selector", async () => {
    await openDialog();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByTestId("worktree-group")).not.toBeInTheDocument();
    expect(screen.getByTestId("worktree-selector")).toHaveFocus();
  });

  it("WTS-FR-05: Tab from the last control wraps to the first control of the dialog", async () => {
    const dialog = await openDialog();
    const cancel = screen.getByRole("button", { name: "Cancel" });
    // Create is disabled while the Branch field is empty, so Cancel is last.
    cancel.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(screen.getByRole("button", { name: "Close" })).toHaveFocus();
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });
});
