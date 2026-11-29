/**
 * A dialog element with the modal keyboard rules of `useModalFocus`: focus
 * moves in when it opens, Tab and Shift+Tab stay inside, Escape closes, and
 * focus goes back to the opener when it closes.
 *
 * It renders only the dialog element. The caller keeps its own scrim, class
 * names and content, so the layout of the dialog does not change.
 */
import { useRef, type HTMLAttributes } from "react";

import { useModalFocus, type ModalFocusOptions } from "../hooks/useModalFocus";

export function FocusTrapDialog({
  onClose,
  returnFocus,
  initialFocus,
  children,
  ...rest
}: HTMLAttributes<HTMLDivElement> &
  ModalFocusOptions & {
    /** Escape calls it. Null, or a handler that does nothing, keeps it open. */
    onClose: (() => void) | null;
  }) {
  const ref = useRef<HTMLDivElement>(null);
  useModalFocus(ref, onClose, { returnFocus, initialFocus });
  return (
    <div ref={ref} role="dialog" aria-modal="true" {...rest}>
      {children}
    </div>
  );
}
