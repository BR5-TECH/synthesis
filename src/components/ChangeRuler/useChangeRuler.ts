/**
 * The measurement behind the change ruler
 * (`../../../specifications/ui/CRL-change-ruler.md` CRL-FR-JYVP,
 * CRL-FR-FBFM, CRL-FR-HNFO).
 *
 * The hook finds the element that scrolls, reads the changed elements in it,
 * and keeps the result while the content, the layout, and the size change. A
 * scroll moves the band alone and measures nothing.
 */
import { useEffect, useRef, useState } from "react";

import { logWarn } from "../../logging";
import { CHANGE_ATTR, collectRuns, type ChangeElement, type ChangeRun } from "./measure";

export interface RulerGeometry {
  runs: ChangeRun[];
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
  /** Where the scroller's visible part starts, below the ruler's own top. */
  trackTop: number;
}

const EMPTY: RulerGeometry = {
  runs: [],
  scrollTop: 0,
  scrollHeight: 0,
  clientHeight: 0,
  trackTop: 0,
};

/** The attributes whose change can move, add, or remove a change. */
const WATCHED_ATTRIBUTES = [CHANGE_ATTR, "data-hunk", "class", "style", "hidden", "open"];

function sameRuns(a: ChangeRun[], b: ChangeRun[]): boolean {
  if (a.length !== b.length) return false;
  return a.every(
    (run, i) =>
      run.top === b[i].top &&
      run.height === b[i].height &&
      run.kind === b[i].kind &&
      run.id === b[i].id,
  );
}

function sameGeometry(a: RulerGeometry, b: RulerGeometry): boolean {
  return (
    a.scrollTop === b.scrollTop &&
    a.scrollHeight === b.scrollHeight &&
    a.clientHeight === b.clientHeight &&
    a.trackTop === b.trackTop &&
    sameRuns(a.runs, b.runs)
  );
}

type Frame = { cancel: () => void };

function nextFrame(callback: () => void): Frame {
  if (typeof requestAnimationFrame === "function") {
    const id = requestAnimationFrame(callback);
    return { cancel: () => cancelAnimationFrame(id) };
  }
  const id = setTimeout(callback, 16);
  return { cancel: () => clearTimeout(id) };
}

export function useChangeRuler({
  rootRef,
  getScroller,
  collect,
  watch,
  enabled = true,
}: {
  /** The ruler's own element. Its parent holds the scroller. */
  rootRef: React.RefObject<HTMLElement | null>;
  /** The element that scrolls, read again at every measurement. */
  getScroller: () => HTMLElement | null;
  /** The changed elements in the scroller. */
  collect: (scroller: HTMLElement) => ChangeElement[];
  /** A value whose change means the scroller can be another element. */
  watch?: unknown;
  enabled?: boolean;
}): { geometry: RulerGeometry; remeasure: () => void } {
  const [geometry, setGeometry] = useState<RulerGeometry>(EMPTY);
  const getScrollerRef = useRef(getScroller);
  const collectRef = useRef(collect);
  getScrollerRef.current = getScroller;
  collectRef.current = collect;
  const remeasureRef = useRef<() => void>(() => {});

  useEffect(() => {
    const root = rootRef.current;
    if (!enabled || !root) {
      setGeometry(EMPTY);
      return;
    }
    let frame: Frame | null = null;
    let scroller: HTMLElement | null = null;
    let failed = false;

    const update = (next: RulerGeometry) =>
      setGeometry((prev) => (sameGeometry(prev, next) ? prev : next));

    const onScroll = () => {
      const el = scroller;
      if (!el) return;
      setGeometry((prev) =>
        prev.scrollTop === el.scrollTop ? prev : { ...prev, scrollTop: el.scrollTop },
      );
    };

    const resize =
      typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => schedule());

    const attach = (next: HTMLElement | null) => {
      if (next === scroller) return;
      scroller?.removeEventListener("scroll", onScroll);
      resize?.disconnect();
      scroller = next;
      next?.addEventListener("scroll", onScroll, { passive: true });
    };

    const measure = () => {
      try {
        const next = getScrollerRef.current();
        attach(next);
        if (!next) {
          update(EMPTY);
          return;
        }
        // `observe` on a watched element does nothing, so this adds only the
        // content that is new since the last measurement.
        resize?.observe(next);
        for (const child of next.children) resize?.observe(child);
        const runs = collectRuns(next, collectRef.current(next));
        const trackTop =
          next.getBoundingClientRect().top - root.getBoundingClientRect().top + next.clientTop;
        update({
          runs,
          scrollTop: next.scrollTop,
          scrollHeight: next.scrollHeight,
          clientHeight: next.clientHeight,
          trackTop,
        });
        failed = false;
      } catch (error) {
        // One record for a failure that repeats on every frame is enough.
        if (!failed) {
          logWarn(["frontend"], "change ruler: measure failed", { error: String(error) });
        }
        failed = true;
      }
    };

    function schedule() {
      if (frame) return;
      frame = nextFrame(() => {
        frame = null;
        measure();
      });
    }
    remeasureRef.current = schedule;

    // CRL-FR-JYVP: the content, its layout, or the scroller's size changed.
    const mutation =
      typeof MutationObserver === "undefined"
        ? null
        : new MutationObserver((records) => {
            // The ruler draws its own marks; a change to them is not a change
            // to the content, and measuring on it would never stop.
            if (records.some((record) => !root.contains(record.target))) schedule();
          });
    const host = root.parentElement;
    if (host) {
      mutation?.observe(host, {
        subtree: true,
        childList: true,
        characterData: true,
        attributes: true,
        attributeFilter: WATCHED_ATTRIBUTES,
      });
    }

    measure();
    return () => {
      frame?.cancel();
      frame = null;
      mutation?.disconnect();
      attach(null);
      remeasureRef.current = () => {};
    };
  }, [rootRef, enabled, watch]);

  return { geometry, remeasure: () => remeasureRef.current() };
}
