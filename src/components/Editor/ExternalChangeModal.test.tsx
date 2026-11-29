/**
 * The Editor's external-change modal (`EXC-editor-external-change.md`
 * EXC-FR-TYKX, EXC-FR-VTUH): it is blocking, so it takes the focus and keeps
 * Tab inside, and it has two resolutions and no third, so Escape takes none.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

import { ExternalChangeModal } from "./regions";

afterEach(cleanup);

describe("the external-change modal", () => {
  it("EXC-FR-VTUH, EXC-FR-TYKX: the modal takes the focus and Tab stays on its two resolutions", () => {
    render(<ExternalChangeModal name="notes.md" onLoad={vi.fn()} onKeep={vi.fn()} />);
    const modal = screen.getByRole("dialog", { name: "“notes.md” changed on disk" });
    expect(modal).toHaveAttribute("aria-modal", "true");
    const load = screen.getByRole("button", { name: "Load from filesystem" });
    const keep = screen.getByRole("button", { name: "Keep my version" });
    expect(load).toHaveFocus();
    keep.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(load).toHaveFocus();
    fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(keep).toHaveFocus();
  });

  it("EXC-FR-TYKX: Escape takes no resolution", () => {
    const onLoad = vi.fn();
    const onKeep = vi.fn();
    render(<ExternalChangeModal name="notes.md" onLoad={onLoad} onKeep={onKeep} />);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onLoad).not.toHaveBeenCalled();
    expect(onKeep).not.toHaveBeenCalled();
  });
});
