/**
 * Two modal dialogs open at the same time (`modalStack.ts`): the dialog on top
 * keeps the keyboard. A dialog that opens under it takes no focus and handles
 * no Tab or Escape until the top dialog closes, and then it takes its first
 * focus. Also: focus goes back to an opener that is disabled while the dialog
 * is open, once the opener is enabled again.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { useState, type CSSProperties } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

import { FocusTrapDialog } from "../components/FocusTrapDialog";

afterEach(cleanup);

const scrim = (zIndex: number): CSSProperties => ({ position: "fixed", zIndex });

function tab(shift = false) {
  fireEvent.keyDown(window, { key: "Tab", shiftKey: shift });
}
function escape() {
  fireEvent.keyDown(window, { key: "Escape" });
}

/**
 * A page with two dialogs: "Upper" on a scrim of z-index 20 and "Lower" on a
 * scrim of z-index 10. Each opens with its own button and the test chooses
 * the order.
 */
function TwoDialogs({
  onCloseUpper,
  onCloseLower,
  lowerAutoFocus = false,
}: {
  onCloseUpper?: () => void;
  onCloseLower?: () => void;
  lowerAutoFocus?: boolean;
}) {
  const [upper, setUpper] = useState(false);
  const [lower, setLower] = useState(false);
  return (
    <>
      <button onClick={() => setUpper(true)}>Open upper</button>
      <button onClick={() => setLower(true)}>Open lower</button>
      {lower && (
        <div style={scrim(10)}>
          <FocusTrapDialog
            aria-label="Lower"
            onClose={() => {
              onCloseLower?.();
              setLower(false);
            }}
          >
            <input aria-label="Lower field" autoFocus={lowerAutoFocus} />
            <button onClick={() => setLower(false)}>Lower done</button>
          </FocusTrapDialog>
        </div>
      )}
      {upper && (
        <div style={scrim(20)}>
          <FocusTrapDialog
            aria-label="Upper"
            onClose={() => {
              onCloseUpper?.();
              setUpper(false);
            }}
          >
            <button>Upper first</button>
            <button onClick={() => setUpper(false)}>Upper done</button>
          </FocusTrapDialog>
        </div>
      )}
    </>
  );
}

describe("two modal dialogs at once", () => {
  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: a dialog that opens under the dialog on top does not take the focus", () => {
    render(<TwoDialogs />);
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    expect(screen.getByRole("button", { name: "Upper first" })).toHaveFocus();
    // An event opens the lower dialog; the focus stays where it is.
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    expect(screen.getByRole("dialog", { name: "Lower" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Upper first" })).toHaveFocus();
  });

  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: an autoFocus field of the dialog under it gives the focus back", () => {
    render(<TwoDialogs lowerAutoFocus />);
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    expect(screen.getByRole("button", { name: "Upper first" })).toHaveFocus();
  });

  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: only the dialog on top handles Tab", () => {
    render(<TwoDialogs />);
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    const upperDone = screen.getByRole("button", { name: "Upper done" });
    upperDone.focus();
    tab();
    expect(screen.getByRole("button", { name: "Upper first" })).toHaveFocus();
    tab(true);
    expect(upperDone).toHaveFocus();
  });

  it("SNV-FR-MDKF, SNV-FR-56, DFI-FR-EBIL: only the dialog on top handles Escape", () => {
    const onCloseUpper = vi.fn();
    const onCloseLower = vi.fn();
    render(<TwoDialogs onCloseUpper={onCloseUpper} onCloseLower={onCloseLower} />);
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    escape();
    expect(onCloseUpper).toHaveBeenCalledTimes(1);
    expect(onCloseLower).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog", { name: "Upper" })).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Lower" })).toBeInTheDocument();
  });

  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: when the dialog on top closes, the dialog under it takes its first focus and the keyboard", () => {
    const onCloseLower = vi.fn();
    render(<TwoDialogs onCloseLower={onCloseLower} />);
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    fireEvent.click(screen.getByRole("button", { name: "Upper done" }));
    expect(screen.getByRole("textbox", { name: "Lower field" })).toHaveFocus();
    const lowerDone = screen.getByRole("button", { name: "Lower done" });
    lowerDone.focus();
    tab();
    expect(screen.getByRole("textbox", { name: "Lower field" })).toHaveFocus();
    escape();
    expect(onCloseLower).toHaveBeenCalledTimes(1);
  });

  it("SNV-FR-MDKF, SNV-FR-56, CMW-FR-12: the dialog that waited gives the focus back to the element that had it before it took the focus", () => {
    render(<TwoDialogs />);
    const openUpper = screen.getByRole("button", { name: "Open upper" });
    openUpper.focus();
    fireEvent.click(openUpper);
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    // The upper dialog gives the focus back to its opener; the lower dialog
    // then takes it and, when it closes, gives it back to that opener too.
    fireEvent.click(screen.getByRole("button", { name: "Upper done" }));
    escape();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(openUpper).toHaveFocus();
  });

  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: a dialog that opens above the open one takes the focus, and gives it back into that dialog", () => {
    render(<TwoDialogs />);
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    const field = screen.getByRole("textbox", { name: "Lower field" });
    expect(field).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    expect(screen.getByRole("button", { name: "Upper first" })).toHaveFocus();
    escape();
    expect(screen.queryByRole("dialog", { name: "Upper" })).not.toBeInTheDocument();
    expect(field).toHaveFocus();
  });

  it("SNV-FR-56: a dialog under the top one that closes does not move the focus", () => {
    render(<TwoDialogs />);
    fireEvent.click(screen.getByRole("button", { name: "Open upper" }));
    fireEvent.click(screen.getByRole("button", { name: "Open lower" }));
    const upperFirst = screen.getByRole("button", { name: "Upper first" });
    // The lower dialog closes by an event of its own.
    fireEvent.click(screen.getByRole("button", { name: "Lower done" }));
    expect(screen.queryByRole("dialog", { name: "Lower" })).not.toBeInTheDocument();
    expect(upperFirst).toHaveFocus();
  });

  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: of two dialogs with the same z-index, the one later in the document is on top", () => {
    function SameLevel() {
      const [early, setEarly] = useState(false);
      return (
        <>
          <button onClick={() => setEarly(true)}>Open early</button>
          {early && (
            <FocusTrapDialog aria-label="Early" onClose={null}>
              <button>Early button</button>
            </FocusTrapDialog>
          )}
          <FocusTrapDialog aria-label="Late" onClose={null}>
            <button>Late button</button>
          </FocusTrapDialog>
        </>
      );
    }
    render(<SameLevel />);
    expect(screen.getByRole("button", { name: "Late button" })).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "Open early" }));
    expect(screen.getByRole("dialog", { name: "Early" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Late button" })).toHaveFocus();
    tab();
    expect(screen.getByRole("button", { name: "Late button" })).toHaveFocus();
  });

  it("SNV-FR-MDKF, SNV-FR-56, GLW-FR-ONEV: a dialog inside another dialog is on top of it", () => {
    function Nested() {
      const [inner, setInner] = useState(false);
      return (
        <div style={scrim(50)}>
          <FocusTrapDialog aria-label="Outer" onClose={null}>
            <button onClick={() => setInner(true)}>Open inner</button>
            {inner && (
              <FocusTrapDialog aria-label="Inner" onClose={() => setInner(false)}>
                <button>Inner button</button>
              </FocusTrapDialog>
            )}
          </FocusTrapDialog>
        </div>
      );
    }
    render(<Nested />);
    const openInner = screen.getByRole("button", { name: "Open inner" });
    openInner.focus();
    fireEvent.click(openInner);
    expect(screen.getByRole("button", { name: "Inner button" })).toHaveFocus();
    escape();
    expect(screen.queryByRole("dialog", { name: "Inner" })).not.toBeInTheDocument();
    expect(openInner).toHaveFocus();
  });
});

describe("an opener that is disabled while the dialog is open", () => {
  /** A Commit button that its page disables while the window is open. */
  function DisablingPage() {
    const [open, setOpen] = useState(false);
    const [busy, setBusy] = useState(false);
    return (
      <>
        <button
          disabled={busy}
          onClick={() => {
            setOpen(true);
            setBusy(true);
          }}
        >
          Commit
        </button>
        <button onClick={() => setBusy(false)}>Settle</button>
        <button>Elsewhere</button>
        {open && (
          <FocusTrapDialog aria-label="Message" onClose={() => setOpen(false)}>
            <textarea aria-label="Text" />
          </FocusTrapDialog>
        )}
      </>
    );
  }

  it("CMW-FR-12: focus goes back to the opener once it is enabled again", async () => {
    render(<DisablingPage />);
    const commit = screen.getByRole("button", { name: "Commit" });
    commit.focus();
    fireEvent.click(commit);
    expect(screen.getByRole("textbox", { name: "Text" })).toHaveFocus();
    escape();
    expect(commit).toBeDisabled();
    expect(commit).not.toHaveFocus();
    // The page enables the button after the window closed, as the Changes
    // panel does when its commit promise settles.
    fireEvent.click(screen.getByRole("button", { name: "Settle" }));
    await waitFor(() => expect(commit).toHaveFocus());
  });

  it("CMW-FR-12: focus that went to another control first stays there", async () => {
    render(<DisablingPage />);
    const commit = screen.getByRole("button", { name: "Commit" });
    commit.focus();
    fireEvent.click(commit);
    escape();
    const elsewhere = screen.getByRole("button", { name: "Elsewhere" });
    elsewhere.focus();
    fireEvent.click(screen.getByRole("button", { name: "Settle" }));
    await waitFor(() => expect(commit).toBeEnabled());
    // One more turn of the queue, for an observer that would act late.
    await act(async () => {
      await Promise.resolve();
    });
    expect(elsewhere).toHaveFocus();
  });
});
