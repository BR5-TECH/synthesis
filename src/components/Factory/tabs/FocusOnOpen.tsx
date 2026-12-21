/**
 * The focus of a Factory tab that opens (`TAB-tabs.md` TAB-FR-RHHY,
 * `INB-decision-inbox.md` INB-FR-NGPZ). A key such as **A** in the decision
 * inbox opens a tab and unmounts the list that held the focus, so the focus
 * falls to the page. This marker then moves the focus to the root of the new
 * tab, once the tab shows more than its loading line. It takes no focus that
 * a control already holds.
 */
import { useEffect, useRef } from "react";

/** The attribute of a tab root that the marker focused. */
export const TAB_ROOT_ATTR = "data-tab-root";

export function FocusOnOpen() {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const marker = ref.current;
    const host = marker?.parentElement;
    if (!marker || !host) return;
    // True where the work is done: the tab root holds the focus, or a control does.
    const place = (): boolean => {
      const active = document.activeElement;
      if (active && active !== document.body) return true;
      const root = Array.from(host.children).find((c) => c !== marker);
      if (!(root instanceof HTMLElement) || root.getAttribute("role") === "status") return false;
      if (!root.hasAttribute("tabindex")) root.tabIndex = -1;
      root.setAttribute(TAB_ROOT_ATTR, "");
      root.focus({ preventScroll: true });
      return true;
    };
    if (place()) return;
    // The author acts before the tab shows: the marker then moves no focus.
    const stop = () => {
      observer.disconnect();
      window.removeEventListener("pointerdown", stop, true);
      window.removeEventListener("keydown", stop, true);
    };
    const observer = new MutationObserver(() => {
      if (place()) stop();
    });
    observer.observe(host, { childList: true });
    window.addEventListener("pointerdown", stop, true);
    window.addEventListener("keydown", stop, true);
    return stop;
  }, []);
  return <span ref={ref} hidden />;
}
