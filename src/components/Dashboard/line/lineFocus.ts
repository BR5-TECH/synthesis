/**
 * The focus and the scroll of the project line (`PRL-project-line.md`
 * PRL-FR-LNNO, `DSD-dashboard-side.md` DSD-FR-FXZT).
 */
import { useLayoutEffect, useRef, type RefObject } from "react";

const stopOf = (root: ParentNode | null | undefined, key: string) =>
  [...(root?.querySelectorAll<HTMLElement>("[data-stop]") ?? [])].find((el) => el.dataset.stop === key) ?? null;

/** A stop that is not in the tab order reads as a free focus (`useLostFocus`), so it enters the order first. */
function focusStop(stop: HTMLElement, options?: FocusOptions): void {
  stop.tabIndex = 0;
  stop.focus(options);
}

const lost = () => document.activeElement === null || document.activeElement === document.body;

/**
 * A new measure draws every stop again, so the stop that has the focus can go
 * and come back. The focus returns to it, or to a count where the line does not
 * name it any more.
 */
export function useKeptFocus(root: RefObject<HTMLElement | null>): void {
  const held = useRef<HTMLElement | null>(null);
  // Read while the old stops still stand.
  const focused = document.activeElement;
  if (focused instanceof HTMLElement && focused.dataset.stop && root.current?.contains(focused)) held.current = focused;
  useLayoutEffect(() => {
    if (!held.current) return;
    // After each render of this measure, and before the page moves a lost focus to the composer.
    queueMicrotask(() => {
      const before = held.current;
      held.current = null;
      // A stop that still stands lost its focus to the author, who moved it elsewhere.
      const key = before && !before.isConnected ? before.dataset.stop : null;
      if (!key || !lost()) return;
      const stop = stopOf(root.current, key) ?? root.current?.querySelector<HTMLElement>('[data-stop^="fold:"], [data-current]');
      if (stop) focusStop(stop, { preventScroll: true });
    });
  });
}

/** PRL-FR-LNNO: the current milestone is in view first. A line that shows it from its start stays there. */
export function showCurrent(track: HTMLElement | null, key: string | null): void {
  if (!track || !key || track.scrollWidth <= track.clientWidth) return;
  const stop = stopOf(track, key);
  if (!stop) return;
  const end = stop.offsetLeft + stop.offsetWidth;
  const before = Math.max(0, Math.min(80, track.clientWidth - stop.offsetWidth));
  track.scrollLeft = end <= track.clientWidth ? 0 : Math.max(0, stop.offsetLeft - before);
}

/** DSD-FR-FXZT: the focus goes back to the stop that opened the side, also when the line drew it again. */
export function focusStopOr(page: ParentNode | null, key: string | null, other: () => void): void {
  if (!lost()) return;
  const stop = key ? stopOf(page, key) : null;
  if (stop) focusStop(stop);
  else other();
}
