/**
 * The focus of the author when the control that they used goes
 * (`DSH-dashboard.md` DSH-FR-JCWB, `DCC-decision-cards.md` DCC-FR-BRCY): it goes to the
 * composer. WebKit gives a clicked button no focus, so the page remembers the
 * button of the last click.
 */
import { useEffect, type RefObject } from "react";

export function useLostFocus(
  page: RefObject<HTMLElement | null>,
  clicked: RefObject<HTMLElement | null>,
  onLost: RefObject<() => void>,
): void {
  useEffect(() => {
    const root = page.current;
    if (!root || typeof MutationObserver === "undefined") return;
    let frame = 0;
    const look = () => {
      frame = 0;
      const button = clicked.current;
      if (!button || button.isConnected) return;
      clicked.current = null;
      const active = document.activeElement;
      // A frame that takes the focus for its text is no control. A part that moved the
      // focus on its own says so (CFP-FR-VIUZ).
      const free = active === null || active === document.body || (active.getAttribute("tabindex") === "-1" && root.contains(active) && !active.closest("[data-takes-focus]"));
      if (free) onLost.current();
    };
    const observer = new MutationObserver(() => {
      if (frame === 0 && clicked.current && !clicked.current.isConnected) frame = requestAnimationFrame(look);
    });
    observer.observe(root, { childList: true, subtree: true });
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [page, clicked, onLost]);
}
