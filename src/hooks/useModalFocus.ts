/**
 * The keyboard rules of a modal dialog, in one place.
 *
 * A modal dialog takes focus when it opens, keeps Tab and Shift+Tab inside it,
 * closes on Escape, and gives focus back to the element that held it before
 * it opened (for example SNV-FR-56, GIT-FR-VCDG, DFI "keyboard-operable",
 * WSS-FR-DNTR). Each dialog had its own copy of these rules, and the copies
 * did not agree: some had no Escape, some let Tab go to the tree behind the
 * scrim, and some read a stale close handler.
 */
import { useEffect, useRef, useState, type RefObject } from "react";

/**
 * Every control that Tab can reach in a dialog. A link without `href`, a
 * disabled control (also one in a disabled fieldset), and an element with
 * `tabindex="-1"` are not in the list.
 */
export const MODAL_FOCUSABLE = [
  "a[href]",
  "button:not(:disabled)",
  'input:not(:disabled):not([type="hidden"])',
  "select:not(:disabled)",
  "textarea:not(:disabled)",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

export interface ModalFocusOptions {
  /**
   * Where focus goes when the dialog closes. Give it when the opener can
   * unmount before the dialog opens (an entry of a menu that closes). When it
   * is not given, the element that had focus when the dialog opened gets it.
   */
  returnFocus?: HTMLElement | null;
  /**
   * The element that takes focus when the dialog opens. When it is not given,
   * or it gives null, a control of the dialog that already has focus (an
   * `autoFocus` field) keeps it, else the first focusable control takes
   * focus, else the dialog itself.
   */
  initialFocus?: () => HTMLElement | null;
}

/**
 * The controls of `root` that Tab stops on, in document order. Of a radio
 * group with a checked radio, only the checked radio is a stop, as in the
 * browser's own order.
 */
export function modalFocusables(root: HTMLElement | null): HTMLElement[] {
  // Sorted, because not every DOM gives a selector list in document order
  // (jsdom does not when the list has `:disabled`).
  const all = Array.from(root?.querySelectorAll<HTMLElement>(MODAL_FOCUSABLE) ?? []).sort(
    (a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1),
  );
  const isRadio = (el: HTMLElement): el is HTMLInputElement =>
    el instanceof HTMLInputElement && el.type === "radio" && el.name !== "";
  const checkedGroups = new Set(all.filter(isRadio).filter((r) => r.checked).map((r) => r.name));
  return all.filter((el) => !isRadio(el) || el.checked || !checkedGroups.has(el.name));
}

/**
 * Applies the modal keyboard rules to the dialog in `ref` while the caller is
 * mounted.
 *
 * `onClose` is read through a ref, so a handler that changes identity on each
 * render is always current. A dialog that must stay open while it is busy
 * gives an `onClose` that does nothing while busy, or null.
 */
export function useModalFocus(
  ref: RefObject<HTMLElement | null>,
  onClose: (() => void) | null,
  options: ModalFocusOptions = {},
): void {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const optionsRef = useRef(options);
  optionsRef.current = options;
  // Read in the first render, before the commit: an `autoFocus` field of the
  // dialog takes focus in the commit, before any effect can see the opener.
  const [focusedBeforeOpen] = useState(
    () => document.activeElement as HTMLElement | null,
  );

  useEffect(() => {
    const { returnFocus, initialFocus } = optionsRef.current;
    const opener = returnFocus ?? focusedBeforeOpen;
    const dialog = ref.current;
    const active = document.activeElement as HTMLElement | null;
    const kept = active && active !== dialog && dialog?.contains(active) ? active : null;
    const first = initialFocus?.() ?? kept ?? modalFocusables(dialog)[0] ?? null;
    if (first) {
      first.focus();
    } else if (dialog) {
      // A dialog with no control still takes focus, so Escape reaches it and
      // a screen reader reads its name.
      if (!dialog.hasAttribute("tabindex")) dialog.setAttribute("tabindex", "-1");
      dialog.focus();
    }

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCloseRef.current?.();
        return;
      }
      if (e.key !== "Tab") return;
      const root = ref.current;
      const items = modalFocusables(root);
      if (items.length === 0) {
        e.preventDefault();
        return;
      }
      const head = items[0];
      const tail = items[items.length - 1];
      const active = document.activeElement as HTMLElement | null;
      const inside = !!active && !!root?.contains(active);
      // Wrapped rather than allowed to escape: the tree behind the scrim is
      // not reachable while a modal is over it.
      if (e.shiftKey && (active === head || !inside)) {
        e.preventDefault();
        tail.focus();
      } else if (!e.shiftKey && (active === tail || !inside)) {
        e.preventDefault();
        head.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      // Focus goes back where it came from, so a dismissal lands the author on
      // the control that opened the dialog.
      if (opener?.isConnected && !ref.current?.contains(opener)) opener.focus();
    };
    // Mount-only: a second run would move focus back to the first control on
    // each render of the caller.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
