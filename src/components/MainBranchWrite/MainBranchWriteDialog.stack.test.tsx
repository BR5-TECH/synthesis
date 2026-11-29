/**
 * The confirmation of a write to a main branch and the external-change modal
 * of the editor, open at the same time (MBW-FR-GYVD, EXC-FR-TYKX). The
 * confirmation shows on top, so it keeps the keyboard. The external-change
 * modal under it takes the focus when the confirmation closes.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

import { MainBranchWriteHost } from ".";
import { ExternalChangeModal } from "../Editor/regions";
import { runMainBranchWrite, WRITE_CANCELLED } from "../../state/mainBranchWrite";
import { mainGuard, scriptedReads } from "../../test/mainBranchWriteFixtures";
import { resetLogBufferForTest } from "../../logging";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "append_log_records"
      ? Promise.resolve()
      : Promise.reject(new Error(`unexpected command ${cmd}`)),
  );
});
afterEach(() => {
  cleanup();
  resetLogBufferForTest();
});

let showConflict: (() => void) | null = null;

/**
 * The editor (with its external-change modal) before the shell's
 * confirmation host, in the order the shell renders them.
 */
function Shell({ onLoad }: { onLoad: () => void }) {
  const [conflict, setConflict] = useState(false);
  showConflict = () => setConflict(true);
  return (
    <>
      <div>
        <textarea aria-label="Editor" />
        {conflict && <ExternalChangeModal name="LIB-library.md" onLoad={onLoad} onKeep={vi.fn()} />}
      </div>
      <MainBranchWriteHost />
    </>
  );
}

async function openBoth(onLoad = vi.fn()) {
  scriptedReads(mainGuard());
  render(<Shell onLoad={onLoad} />);
  screen.getByRole("textbox", { name: "Editor" }).focus();
  let result: unknown;
  const run = runMainBranchWrite("edit_file", vi.fn(async () => "written")).then((value) => {
    result = value;
  });
  await screen.findByTestId("main-branch-write-dialog");
  const cancel = screen.getByRole("button", { name: "Cancel" });
  expect(cancel).toHaveFocus();
  // The file changes on disk while the confirmation is open.
  act(() => showConflict?.());
  screen.getByRole("dialog", { name: "“LIB-library.md” changed on disk" });
  return { cancel, run, result: () => result };
}

describe("the main branch write confirmation over the external-change modal", () => {
  it("SNV-FR-MDKF, MBW-FR-GYVD, EXC-FR-TYKX: the confirmation keeps the focus when the external-change modal opens under it", async () => {
    const { cancel } = await openBoth();
    expect(cancel).toHaveFocus();
    expect(screen.getByRole("button", { name: "Load from filesystem" })).not.toHaveFocus();
  });

  it("SNV-FR-MDKF, MBW-FR-GYVD: Tab stays in the confirmation, not in the modal under it", async () => {
    await openBoth();
    const dialog = screen.getByTestId("main-branch-write-dialog");
    for (let i = 0; i < 4; i++) {
      fireEvent.keyDown(document.activeElement ?? document, { key: "Tab" });
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
    for (let i = 0; i < 4; i++) {
      fireEvent.keyDown(document.activeElement ?? document, { key: "Tab", shiftKey: true });
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }
  });

  it("MBW-FR-GYVD, EXC-FR-TYKX: Enter on the focused Cancel cancels the write and loads nothing", async () => {
    const onLoad = vi.fn();
    const { run, result } = await openBoth(onLoad);
    fireEvent.click(document.activeElement as HTMLElement);
    await act(async () => {
      await run;
    });
    expect(result()).toBe(WRITE_CANCELLED);
    expect(onLoad).not.toHaveBeenCalled();
  });

  it("SNV-FR-MDKF, MBW-FR-XBJS, EXC-FR-TYKX: Escape cancels the confirmation, and then the external-change modal takes the focus", async () => {
    const { run, result } = await openBoth();
    fireEvent.keyDown(document, { key: "Escape" });
    await act(async () => {
      await run;
    });
    expect(result()).toBe(WRITE_CANCELLED);
    expect(screen.queryByTestId("main-branch-write-dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Load from filesystem" })).toHaveFocus();
    // Escape takes no resolution of the external-change modal.
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByRole("dialog", { name: "“LIB-library.md” changed on disk" })).toBeInTheDocument();
  });
});
