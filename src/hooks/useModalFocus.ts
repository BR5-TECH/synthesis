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
import { isImeComposing } from "../imeComposition";
import { useEffect, useRef, useState, type RefObject } from "react";

import { closeModal, openModal, startTopModal, topModal, type OpenModal } from "./modalStack";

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
  "summary",
  '[contenteditable]:not([contenteditable="false"]):not([tabindex="-1"])',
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
  /**
   * Read when the dialog closes. False keeps focus where it is, for a dialog
   * that gives focus to the next dialog it opens. When it is not given, focus
   * goes back.
   */
  returnFocusOnClose?: () => boolean;
  /**
   * True to read the keys in the capture phase of the document, before the
   * controls of the page see them, and to stop Escape there. For a dialog
   * that other key handlers of the page must not see an Escape of.
   */
  capture?: boolean;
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

/** True when nothing has focus: the focused element was removed, or none was set. */
function focusIsLost(): boolean {
  const active = document.activeElement;
  return !active || active === document.body || !active.isConnected;
}

/**
 * Gives focus back to `opener`. An opener that is disabled now (a button that
 * its page disables while the dialog is open) gets focus when it is enabled
 * again, if nothing took focus before that.
 */
function giveFocusBack(opener: HTMLElement | null): void {
  if (!opener?.isConnected) return;
  if (!opener.matches(":disabled")) {
    opener.focus();
    return;
  }
  const stop = () => {
    observer.disconnect();
    document.removeEventListener("focusin", stop, true);
  };
  const observer = new MutationObserver(() => {
    if (!opener.isConnected) return stop();
    if (opener.matches(":disabled")) return;
    stop();
    if (focusIsLost()) opener.focus();
  });
  observer.observe(opener, { attributes: true, attributeFilter: ["disabled"] });
  // Focus that goes to another element first stays there.
  document.addEventListener("focusin", stop, true);
}

/**
 * Applies the modal keyboard rules to the dialog in `ref` while the caller is
 * mounted.
 *
 * `onClose` is read through a ref, so a handler that changes identity on each
 * render is always current. A dialog that must stay open while it is busy
 * gives an `onClose` that does nothing while busy, or null.
 *
 * Only the dialog on top has the keyboard (`modalStack.ts`). A dialog that
 * opens under another one takes no focus and handles no key until the dialog
 * above it closes. Then it takes its first focus.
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
    const dialog = ref.current;
    const active = document.activeElement as HTMLElement | null;
    // An `autoFocus` field of the dialog took focus in the commit.
    const autoFocused = active && active !== dialog && dialog?.contains(active) ? active : null;
    let opener: HTMLElement | null = null;

    const entry: OpenModal = {
      root: () => ref.current,
      started: false,
      start: () => {
        entry.started = true;
        const { returnFocus, initialFocus } = optionsRef.current;
        const root = ref.current;
        if (!opener) {
          // A dialog that waited under another one returns focus to the
          // element that had it when the dialog above closed.
          const now = document.activeElement as HTMLElement | null;
          const outside = now && now !== document.body && !root?.contains(now) ? now : null;
          opener = returnFocus ?? outside ?? focusedBeforeOpen;
        }
        const kept = autoFocused?.isConnected ? autoFocused : null;
        const first = initialFocus?.() ?? kept ?? modalFocusables(root)[0] ?? null;
        if (first) {
          first.focus();
        } else if (root) {
          // A dialog with no control still takes focus, so Escape reaches it and
          // a screen reader reads its name.
          if (!root.hasAttribute("tabindex")) root.setAttribute("tabindex", "-1");
          root.focus();
        }
      },
    };

    if (openModal(entry)) {
      opener = optionsRef.current.returnFocus ?? focusedBeforeOpen;
      entry.start();
    } else if (autoFocused && focusedBeforeOpen?.isConnected) {
      // Under another dialog: the focus that an `autoFocus` field took goes
      // back to the dialog on top.
      focusedBeforeOpen.focus();
    }

    const onKey = (e: KeyboardEvent) => {
      if (topModal() !== entry) return;
      // SNV-FR-PZJJ: an Escape that drops an IME composition closes no dialog.
      if (e.key === "Escape" && !isImeComposing(e)) {
        // An inner control that used the Escape itself (a list that closes)
        // keeps the dialog open.
        if (e.defaultPrevented) return;
        e.preventDefault();
        if (optionsRef.current.capture) e.stopPropagation();
        onCloseRef.current?.();
        return;
      }
      // A control that used the Tab itself, such as a list of suggestions, keeps the focus.
      if (e.key !== "Tab" || e.defaultPrevented) return;
      const root = ref.current;
      const items = modalFocusables(root);
      if (items.length === 0) {
        e.preventDefault();
        return;
      }
      const focused = document.activeElement as HTMLElement | null;
      const inside = !!focused && !!root?.contains(focused);
      const at = focused ? items.indexOf(focused) : -1;
      // An element of the dialog that is no stop of the list, such as a text
      // editor, moves in the way of the browser.
      if (inside && at < 0) return;
      // Each step is made here, and not only the wrap at the ends: WebKit does
      // not stop at a button by default, so there the last field of a dialog
      // would let the focus go to the page behind the scrim.
      e.preventDefault();
      const step = e.shiftKey ? -1 : 1;
      let next = at < 0 ? (e.shiftKey ? items.length : -1) : at;
      for (let tries = 0; tries < items.length; tries += 1) {
        next = (next + step + items.length) % items.length;
        items[next].focus();
        // A stop that is not drawn takes no focus.
        if (document.activeElement === items[next]) return;
      }
    };
    const capture = optionsRef.current.capture === true;
    const target: Window | Document = capture ? document : window;
    target.addEventListener("keydown", onKey as EventListener, capture);
    return () => {
      target.removeEventListener("keydown", onKey as EventListener, capture);
      closeModal(entry);
      // Focus goes back where it came from, so a dismissal lands the author on
      // the control that opened the dialog. Only a dialog that had the focus
      // gives it back: a dialog under another one leaves it to the top one.
      const giveBack = optionsRef.current.returnFocusOnClose?.() ?? true;
      if (entry.started && giveBack && focusIsLost() && !ref.current?.contains(opener)) {
        giveFocusBack(opener);
      }
      startTopModal();
    };
    // Mount-only: a second run would move focus back to the first control on
    // each render of the caller.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
