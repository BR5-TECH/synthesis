/**
 * The modal keyboard rules of `useModalFocus` and `FocusTrapDialog`: focus
 * moves in, Tab stays inside, Escape closes through the current handler, and
 * focus goes back to the opener.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

import { FocusTrapDialog } from "../components/FocusTrapDialog";
import { modalFocusables } from "./useModalFocus";

afterEach(cleanup);

function tab(shift = false) {
  fireEvent.keyDown(window, { key: "Tab", shiftKey: shift });
}

/** A page with an opener button that opens a dialog with every kind of control. */
function Page({
  onClose,
  busy = false,
  autoFocusNote = false,
}: {
  onClose?: () => void;
  busy?: boolean;
  autoFocusNote?: boolean;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button onClick={() => setOpen(true)}>Open</button>
      <button>Behind</button>
      {open && (
        <FocusTrapDialog
          aria-label="Probe"
          onClose={
            busy
              ? null
              : () => {
                  onClose?.();
                  setOpen(false);
                }
          }
        >
          <a href="#help">Help</a>
          <a>No href</a>
          <button disabled>Off</button>
          <select aria-label="Kind">
            <option>a</option>
          </select>
          <textarea aria-label="Note" autoFocus={autoFocusNote} />
          <input type="hidden" />
          <fieldset disabled>
            <input aria-label="In disabled fieldset" />
          </fieldset>
          <button>Done</button>
        </FocusTrapDialog>
      )}
    </>
  );
}

describe("useModalFocus", () => {
  it("GLW-FR-ONEV, DFI-FR-EBIL: the dialog is modal and focus moves to its first control, a link included", () => {
    render(<Page />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const dialog = screen.getByRole("dialog", { name: "Probe" });
    expect(dialog).toHaveAttribute("aria-modal", "true");
    expect(screen.getByRole("link", { name: "Help" })).toHaveFocus();
  });

  it("NFI-FR-13, NFW-FR-12: a field with autoFocus keeps the focus", () => {
    render(<Page autoFocusNote />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(screen.getByRole("textbox", { name: "Note" })).toHaveFocus();
  });

  it("GLW-FR-ONEV: the Tab stops are links, selects, textareas and enabled controls, in document order", () => {
    render(<Page />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const names = modalFocusables(screen.getByRole("dialog")).map(
      (el) => el.getAttribute("aria-label") ?? el.textContent,
    );
    expect(names).toEqual(["Help", "Kind", "Note", "Done"]);
  });

  it("GLW-FR-ONEV: Tab from the last control wraps to the first, and Shift+Tab from the first wraps to the last", () => {
    render(<Page />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const done = screen.getByRole("button", { name: "Done" });
    done.focus();
    tab();
    expect(screen.getByRole("link", { name: "Help" })).toHaveFocus();
    tab(true);
    expect(done).toHaveFocus();
  });

  // WebKit stops at no button by default, so the dialog makes each step itself.
  it("GLW-FR-ONEV: Tab goes to the next control, a button included, and does not leave it to the engine", () => {
    render(<Page />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const stops = modalFocusables(screen.getByRole("dialog"));
    stops[0].focus();
    for (const stop of stops.slice(1)) {
      tab();
      expect(stop).toHaveFocus();
    }
  });

  it("GLW-FR-ONEV: Tab with the focus outside the dialog brings it back inside", () => {
    render(<Page />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    screen.getByRole("button", { name: "Behind" }).focus();
    tab();
    expect(screen.getByRole("link", { name: "Help" })).toHaveFocus();
    screen.getByRole("button", { name: "Behind" }).focus();
    tab(true);
    expect(screen.getByRole("button", { name: "Done" })).toHaveFocus();
  });

  it("CMW-FR-12, DFI-FR-EBIL: Escape calls the close handler and focus goes back to the opener", () => {
    const onClose = vi.fn();
    render(<Page onClose={onClose} />);
    const opener = screen.getByRole("button", { name: "Open" });
    opener.focus();
    fireEvent.click(opener);
    expect(opener).not.toHaveFocus();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it("SNV-FR-PZJJ: an Escape that drops an IME composition leaves the dialog open, and the next Escape closes it", () => {
    const onClose = vi.fn();
    render(<Page onClose={onClose} />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    const note = screen.getByRole("textbox", { name: "Note" });
    note.focus();
    fireEvent.keyDown(note, { key: "Escape", isComposing: true });
    fireEvent.keyDown(note, { key: "Escape", keyCode: 229 });
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog", { name: "Probe" })).toBeInTheDocument();

    fireEvent.keyDown(note, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("WSS-FR-DNTR, CMW-FR-09: with no close handler (busy), Escape leaves the dialog open", () => {
    render(<Page busy />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByRole("dialog", { name: "Probe" })).toBeInTheDocument();
  });

  it("DFI-FR-EBIL, GLW-FR-OOYK: Escape calls the handler of the last render, not of the first", () => {
    const calls: string[] = [];
    function Host() {
      const [n, setN] = useState(0);
      return (
        <FocusTrapDialog aria-label="Stale" onClose={() => calls.push(`close ${n}`)}>
          <button onClick={() => setN((v) => v + 1)}>Bump</button>
        </FocusTrapDialog>
      );
    }
    render(<Host />);
    fireEvent.click(screen.getByRole("button", { name: "Bump" }));
    fireEvent.click(screen.getByRole("button", { name: "Bump" }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(calls).toEqual(["close 2"]);
  });

  it("WTS-FR-05: a given return target gets the focus when the opener is gone", () => {
    function Host() {
      const [menu, setMenu] = useState(true);
      const [open, setOpen] = useState(false);
      const [target, setTarget] = useState<HTMLButtonElement | null>(null);
      return (
        <>
          <button ref={setTarget}>Trigger</button>
          {menu && (
            <button
              onClick={() => {
                setMenu(false);
                setOpen(true);
              }}
            >
              Entry
            </button>
          )}
          {open && (
            <FocusTrapDialog aria-label="From menu" onClose={() => setOpen(false)} returnFocus={target}>
              <button>Inside</button>
            </FocusTrapDialog>
          )}
        </>
      );
    }
    render(<Host />);
    const entry = screen.getByRole("button", { name: "Entry" });
    entry.focus();
    fireEvent.click(entry);
    expect(screen.getByRole("button", { name: "Inside" })).toHaveFocus();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByRole("button", { name: "Trigger" })).toHaveFocus();
  });

  it("GLW-FR-ONEV: initialFocus names the control that takes focus", () => {
    render(
      <FocusTrapDialog aria-label="Pick" onClose={null} initialFocus={() => screen.getByLabelText("Second")}>
        <input aria-label="First" />
        <input aria-label="Second" />
      </FocusTrapDialog>,
    );
    expect(screen.getByLabelText("Second")).toHaveFocus();
  });

  it("GLW-FR-ONEV: a dialog with no control takes the focus itself, and Tab stays on it", () => {
    render(
      <FocusTrapDialog aria-label="Empty" onClose={null}>
        <p>Nothing to press</p>
      </FocusTrapDialog>,
    );
    const dialog = screen.getByRole("dialog", { name: "Empty" });
    expect(dialog).toHaveFocus();
    tab();
    expect(dialog).toHaveFocus();
  });

  it("GLW-FR-ONEV: of a radio group with a checked radio, only the checked radio is a Tab stop", () => {
    render(
      <FocusTrapDialog aria-label="Radios" onClose={null}>
        <input type="radio" name="g" aria-label="A" />
        <input type="radio" name="g" aria-label="B" defaultChecked />
        <input type="radio" name="h" aria-label="C" />
        <input type="radio" name="h" aria-label="D" />
      </FocusTrapDialog>,
    );
    const names = modalFocusables(screen.getByRole("dialog")).map((el) => el.getAttribute("aria-label"));
    expect(names).toEqual(["B", "C", "D"]);
    expect(screen.getByLabelText("B")).toHaveFocus();
  });

  it("DFI-FR-EBIL: an inner control that uses Escape itself (stops it) leaves the dialog open", () => {
    const onClose = vi.fn();
    render(
      <FocusTrapDialog aria-label="Inner" onClose={onClose}>
        <input
          aria-label="Combo"
          onKeyDown={(e) => {
            if (e.key === "Escape") e.stopPropagation();
          }}
        />
      </FocusTrapDialog>,
    );
    fireEvent.keyDown(screen.getByLabelText("Combo"), { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
  });

  it("DFI-FR-EBIL: an inner control that prevents the default of Escape leaves the dialog open", () => {
    const onClose = vi.fn();
    render(
      <FocusTrapDialog aria-label="Inner" onClose={onClose}>
        <input
          aria-label="Combo"
          onKeyDown={(e) => {
            if (e.key === "Escape") e.preventDefault();
          }}
        />
      </FocusTrapDialog>,
    );
    fireEvent.keyDown(screen.getByLabelText("Combo"), { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
    // The same key from a control that does not use it closes the dialog.
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("CMW-FR-12, DFI-FR-EBIL: a click on the Close button of the dialog gives focus back to the opener", () => {
    function Host() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button onClick={() => setOpen(true)}>Open</button>
          {open && (
            <FocusTrapDialog aria-label="Closable" onClose={() => setOpen(false)}>
              <input aria-label="Field" />
              <button onClick={() => setOpen(false)}>Close</button>
            </FocusTrapDialog>
          )}
        </>
      );
    }
    render(<Host />);
    const opener = screen.getByRole("button", { name: "Open" });
    opener.focus();
    fireEvent.click(opener);
    const close = screen.getByRole("button", { name: "Close" });
    close.focus();
    fireEvent.click(close);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });
});
