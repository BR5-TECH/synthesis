/**
 * Where the reader stands in the log: at its end, or at a place that does not
 * move (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-KKUM,
 * GLW-FR-KTWX, GLW-FR-KVXI, GLW-FR-TCQP, GLW-FR-SIFJ, GLW-FR-HSFF).
 */

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

/** How near the end the viewport must be for follow to stay enabled. */
const END_SLACK_PX = 8;
/** How near the leading edge the viewport must be to ask for an older page. */
const OLDER_TRIGGER_PX = 48;

/** The first row or header that the reader sees, and where it stands. */
interface Anchor {
  key: string;
  top: number;
  /** The row that this one stands in, for a row of a subagent. */
  within?: Anchor;
}

/** Where the reader stands: at the end, or at a row that stands at `top`. */
export interface ReaderPlace {
  following: boolean;
  at: Anchor | null;
}

export interface Viewport {
  ref: React.RefObject<HTMLDivElement | null>;
  following: boolean;
  onScroll: () => void;
  /** GLW-FR-KTWX: the one act that resumes follow. */
  resume: () => void;
  /** Bring the element of this anchor into view as soon as it is there. */
  bring: (key: string) => void;
  /** Where the reader stands now. */
  place: () => ReaderPlace;
  /** Put the reader back at a place, as soon as its row is there. */
  putBack: (place: ReaderPlace) => void;
  /** The author opens or closes the element of this anchor, so it stays put. */
  hold: (key: string) => void;
}

const topOf = (node: Element) => node.getBoundingClientRect().top;

/** Where one element stands now. */
function placed(viewport: HTMLElement, node: HTMLElement): Anchor {
  const outer = node.parentElement?.closest<HTMLElement>("[data-anchor]");
  return {
    key: node.dataset.anchor as string,
    top: topOf(node) - topOf(viewport),
    ...(outer && viewport.contains(outer) ? { within: placed(viewport, outer) } : {}),
  };
}

/**
 * The first row in sight, or the first header where no row is. A row comes
 * first, because an older page puts its rows between a header and the row that
 * the reader looks at. Of a row that began above the edge and the rows of its
 * subagent, one of the latter is what the reader looks at. A protocol event
 * comes last of the rows, because one control hides them all (GLW-FR-UAXV).
 */
function anchorOf(viewport: HTMLElement): Anchor | null {
  const { top, bottom } = viewport.getBoundingClientRect();
  let header: HTMLElement | null = null;
  let around: HTMLElement | null = null;
  let event: HTMLElement | null = null;
  for (const node of viewport.querySelectorAll<HTMLElement>("[data-anchor]")) {
    const place = node.getBoundingClientRect();
    if (place.bottom <= top) continue;
    if (place.top >= bottom) break;
    if (!node.dataset.anchor?.startsWith("row-")) header ??= node;
    else if (node.dataset.type === "protocol") event ??= node;
    else if (place.top < top && node.querySelector("[data-anchor]")) around = node;
    else return placed(viewport, node);
  }
  const node = around ?? event ?? header;
  return node ? placed(viewport, node) : null;
}

const find = (viewport: HTMLElement, key: string) =>
  [...viewport.querySelectorAll<HTMLElement>("[data-anchor]")].find(
    (node) => node.dataset.anchor === key,
  );

/** The element of an anchor, or of the row around it while its own is not there. */
function findNearest(viewport: HTMLElement, at: Anchor): { node: HTMLElement; at: Anchor } | null {
  for (let next: Anchor | undefined = at; next; next = next.within) {
    const node = find(viewport, next.key);
    if (node) return { node, at: next };
  }
  return null;
}

export function useViewport({
  scope,
  content,
  onNearStart,
}: {
  /** GLW-FR-KWHL: a change of it starts at the end again. */
  scope: string;
  /** Everything that changes what the viewport holds. */
  content: readonly unknown[];
  onNearStart: () => void;
}): Viewport {
  const ref = useRef<HTMLDivElement | null>(null);
  const [following, setFollowing] = useState(true);
  const anchor = useRef<Anchor | null>(null);
  /** What to bring into view. With `top`, it goes back to where it stood. */
  const wanted = useRef<Anchor | { key: string; top: null } | null>(null);
  /** A new place to go back to is a reason of its own to look for it. */
  const [asked, setAsked] = useState(0);
  const held = useRef(false);
  /** Where the hook itself scrolled to, so its own scroll event is known. */
  const own = useRef<number | null>(null);

  useEffect(() => {
    setFollowing(true);
    anchor.current = null;
    wanted.current = null;
    held.current = false;
  }, [scope]);

  // GLW-FR-KKUM: follow keeps the viewport at the end as rows arrive.
  // GLW-FR-TCQP / GLW-FR-KVXI: without follow, what the reader looks at stays
  // where it is, whatever arrived above it or below it.
  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    const back = wanted.current;
    if (back && back.top !== null) {
      const near = findNearest(node, back);
      if (near) {
        // The rows of a subagent are read after the row around them, so the
        // place is kept until its own row is there.
        if (near.at === back) wanted.current = null;
        node.scrollTop += topOf(near.node) - topOf(node) - near.at.top;
        anchor.current = placed(node, near.node);
        own.current = node.scrollTop;
        return;
      }
    }
    const target = back && back.top === null ? find(node, back.key) : undefined;
    if (target) {
      wanted.current = null;
      target.scrollIntoView?.({ block: "start" });
      // The keyboard goes on from the place that was asked for.
      const control = target.matches("button") ? target : target.querySelector<HTMLElement>("button");
      control?.focus({ preventScroll: true });
      // The place that was asked for stays, while its rows are still read.
      anchor.current = placed(node, target);
      own.current = node.scrollTop;
      return;
    }
    if (following && !held.current) {
      node.scrollTop = node.scrollHeight;
      own.current = node.scrollTop;
      return;
    }
    const seen = anchor.current && findNearest(node, anchor.current);
    if (seen) {
      const moved = topOf(seen.node) - topOf(node) - seen.at.top;
      if (moved !== 0) {
        node.scrollTop += moved;
        own.current = node.scrollTop;
      }
      anchor.current = placed(node, seen.node);
    } else anchor.current = anchorOf(node);
    if (held.current) {
      held.current = false;
      // What was opened can push the end away, and then follow is released.
      if (node.scrollHeight - node.scrollTop - node.clientHeight > END_SLACK_PX) {
        setFollowing(false);
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [following, asked, ...content]);

  const onScroll = useCallback(() => {
    const node = ref.current;
    if (!node) return;
    // Only the reader chooses another place to look at.
    if (own.current === null || Math.abs(node.scrollTop - own.current) > 1) {
      anchor.current = anchorOf(node);
      // The reader moved on, so a place that is still read for is given up.
      if (anchor.current) wanted.current = null;
    }
    own.current = null;
    // GLW-FR-KTWX: scrolling away from the end releases follow, and scrolling
    // back to it does not resume follow — only the labelled control does.
    const fromEnd = node.scrollHeight - node.scrollTop - node.clientHeight;
    if (fromEnd > END_SLACK_PX) setFollowing(false);
    if (node.scrollTop <= OLDER_TRIGGER_PX) onNearStart();
  }, [onNearStart]);

  const resume = useCallback(() => {
    const node = ref.current;
    if (node) node.scrollTop = node.scrollHeight;
    wanted.current = null;
    setFollowing(true);
  }, []);

  const bring = useCallback((key: string) => {
    wanted.current = { key, top: null };
    setFollowing(false);
  }, []);

  const place = useCallback(
    (): ReaderPlace => {
      // A place that is still waited for is where the reader stands.
      const back = wanted.current;
      if (back && back.top !== null) return { following, at: back };
      return { following, at: ref.current ? anchorOf(ref.current) : null };
    },
    [following],
  );
  const putBack = useCallback((back: ReaderPlace) => {
    if (back.following || !back.at) return;
    wanted.current = back.at;
    setFollowing(false);
    setAsked((count) => count + 1);
  }, []);

  const hold = useCallback((key: string) => {
    held.current = true;
    wanted.current = null;
    const node = ref.current && find(ref.current, key);
    if (ref.current && node) anchor.current = placed(ref.current, node);
  }, []);

  return { ref, following, onScroll, resume, bring, place, putBack, hold };
}
