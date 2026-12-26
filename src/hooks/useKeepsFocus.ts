/**
 * A control that goes away takes the focus with it, and the browser then gives it to
 * the page behind the dialog. This gives it to the dialog, after each render.
 */
import { useEffect, type RefObject } from "react";

export function useKeepsFocus(dialog: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    if (document.activeElement === document.body) dialog.current?.focus();
  });
}
