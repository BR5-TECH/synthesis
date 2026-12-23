/**
 * The place and the dismissal of a menu that hangs under the button that opened
 * it (`../../../specifications/ui/TRM-terminals.md` TRM-FR-JZPT,
 * `../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-MQKA).
 */
import { useEffect, useRef, type RefObject } from "react";

const EDGE = 8;
const GAP = 4;

/**
 * The menu aligns its trailing edge with the button, stays inside the window,
 * and opens above the button where the space below is too small.
 */
export function placeUnder(anchor: HTMLElement, frame: HTMLElement): { left: number; top: number } {
  const box = anchor.getBoundingClientRect();
  const width = frame.offsetWidth;
  const height = frame.offsetHeight;
  const left = Math.max(EDGE, Math.min(box.right - width, window.innerWidth - width - EDGE));
  const below = box.bottom + GAP;
  const above = box.top - GAP - height;
  const bottomLimit = window.innerHeight - height - EDGE;
  // Below where it fits, else above where it fits, else as low as the window lets it.
  const top = below <= bottomLimit ? below : above >= EDGE ? above : Math.min(below, bottomLimit);
  return { left, top: Math.max(EDGE, top) };
}

/**
 * An activation outside the menu closes it. The opening button toggles the menu
 * itself, so it does not count.
 */
export function useOutsideClose(
  frameRef: RefObject<HTMLElement | null>,
  anchor: HTMLElement,
  onOutside: () => void,
): void {
  const outsideRef = useRef(onOutside);
  outsideRef.current = onOutside;
  useEffect(() => {
    const onEvent = (e: Event) => {
      const node = e.target as Node | null;
      if (node && !frameRef.current?.contains(node) && !anchor.contains(node)) outsideRef.current();
    };
    const events = ["mousedown", "contextmenu", "focusin"] as const;
    events.forEach((name) => document.addEventListener(name, onEvent, true));
    return () => events.forEach((name) => document.removeEventListener(name, onEvent, true));
  }, [anchor, frameRef]);
}
