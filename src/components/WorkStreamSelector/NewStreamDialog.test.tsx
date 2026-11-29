import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

import { NewStreamDialog } from "./NewStreamDialog";
import { resetLogBufferForTest } from "../../logging";
import { otherCommand } from "../../test/invokeMocks";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const calls = (cmd: string) => invokeMock.mock.calls.filter((c) => c[0] === cmd);

/** A backend whose creation stays in flight until `release` is called. */
function pendingCreation() {
  let release: () => void = () => {};
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "list_worktrees_and_branches")
      return Promise.resolve({ worktrees: [], branches: [{ name: "main" }] });
    if (cmd === "create_work_stream")
      return new Promise<void>((resolve) => {
        release = () => resolve();
      });
    return otherCommand(cmd);
  });
  return () => release();
}

function renderDialog() {
  const onClose = vi.fn();
  const onCreated = vi.fn();
  render(<NewStreamDialog activeBranch="main" onClose={onClose} onCreated={onCreated} />);
  return { onClose, onCreated };
}

beforeEach(() => {
  invokeMock.mockReset();
  resetLogBufferForTest();
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

describe("the new stream dialog (WSS-FR-DNTR)", () => {
  it("WSS-FR-DNTR: the dialog is modal", async () => {
    pendingCreation();
    renderDialog();
    expect(await screen.findByRole("dialog")).toHaveAttribute("aria-modal", "true");
  });

  it("WSS-FR-DNTR: Enter during a creation in flight starts no second creation", async () => {
    const release = pendingCreation();
    const { onCreated } = renderDialog();
    const name = within(await screen.findByRole("dialog")).getByLabelText("Name");
    await userEvent.type(name, "docs pass{Enter}");
    await waitFor(() => expect(calls("create_work_stream")).toHaveLength(1));

    await userEvent.type(name, "{Enter}{Enter}");
    expect(calls("create_work_stream")).toHaveLength(1);

    release();
    await waitFor(() => expect(onCreated).toHaveBeenCalledTimes(1));
  });

  it("WSS-FR-DNTR: Escape closes the dialog when no creation is in flight", async () => {
    pendingCreation();
    const { onClose } = renderDialog();
    await screen.findByRole("dialog");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("WSS-FR-DNTR: a click on the scrim does not close the dialog while a creation is in flight", async () => {
    const release = pendingCreation();
    const { onClose, onCreated } = renderDialog();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "docs pass");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(calls("create_work_stream")).toHaveLength(1));

    fireEvent.click(screen.getByTestId("new-stream-scrim"));
    expect(onClose).not.toHaveBeenCalled();

    release();
    await waitFor(() => expect(onCreated).toHaveBeenCalledTimes(1));
  });

  it("WSS-FR-DNTR: a click on the scrim closes the dialog when no creation is in flight", async () => {
    pendingCreation();
    const { onClose } = renderDialog();
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByTestId("new-stream-scrim"));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("WSS-FR-DNTR: Escape does not close the dialog while a creation is in flight", async () => {
    const release = pendingCreation();
    const { onClose, onCreated } = renderDialog();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Name"), "docs pass");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(calls("create_work_stream")).toHaveLength(1));

    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();

    release();
    await waitFor(() => expect(onCreated).toHaveBeenCalledTimes(1));
  });

  it("WSS-FR-DNTR: Tab and Shift+Tab stay inside the dialog", async () => {
    pendingCreation();
    renderDialog();
    const dialog = await screen.findByRole("dialog");
    const name = within(dialog).getByLabelText("Name");
    const create = within(dialog).getByRole("button", { name: "Create" });
    expect(name).toHaveFocus();
    create.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(name).toHaveFocus();
    fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(create).toHaveFocus();
  });

  it("WSS-FR-DNTR, WTS-FR-05: when the dialog closes, focus goes back to the selector it was opened from", async () => {
    pendingCreation();
    const trigger = document.createElement("button");
    trigger.textContent = "Selector";
    document.body.appendChild(trigger);
    try {
      const { unmount } = render(
        <NewStreamDialog activeBranch="main" returnFocus={trigger} onClose={vi.fn()} onCreated={vi.fn()} />,
      );
      await screen.findByRole("dialog");
      expect(trigger).not.toHaveFocus();
      unmount();
      expect(trigger).toHaveFocus();
    } finally {
      trigger.remove();
    }
  });
});
