/**
 * EFR-FR-SROU – EFR-FR-DTSD: the view Find panel's matching over a read-only
 * view.
 *
 * The view renders with React (or with a read-only TipTap editor), and nothing
 * here changes its DOM: the matches are drawn with the CSS Custom Highlight
 * API, which paints over ranges without inserting an element. Where the web
 * view has no such API, the panel still counts, walks, and scrolls (the
 * non-functional requirements of EFR).
 */
import { useEffect, useMemo, useRef, useState } from "react";
import type { RefObject } from "react";
import { logDebug } from "../logging";
import { patchViewFind, useViewFindState } from "../state/viewFind";
import type { LiteralSearchMode } from "../types";
import { useFind, type FindTarget } from "./useFind";
import {
  EMPTY_VIEW_TEXT,
  rangeOf,
  readViewText,
  revealRange,
  type ViewTextIndex,
} from "./viewFindText";

/** The names the stylesheet paints (`::highlight(...)`). */
export const VIEW_FIND_HIGHLIGHT = "find-match";
export const VIEW_FIND_HIGHLIGHT_CURRENT = "find-match--current";

interface HighlightLike {
  new (...ranges: Range[]): object;
}
interface HighlightRegistryLike {
  set(name: string, highlight: object): void;
  get(name: string): object | undefined;
  delete(name: string): boolean;
}

function highlightApi(): { registry: HighlightRegistryLike; Highlight: HighlightLike } | null {
  const css = (globalThis as { CSS?: { highlights?: HighlightRegistryLike } }).CSS;
  const Highlight = (globalThis as { Highlight?: HighlightLike }).Highlight;
  if (!css?.highlights || typeof Highlight !== "function") return null;
  return { registry: css.highlights, Highlight };
}

let missingApiLogged = false;

/**
 * EFR-FR-DPZH: give focus to the view's content — the container when it is a
 * focus stop, else the first focus stop inside it. A view with neither (a Rich
 * reading, a comparison) takes focus on the container itself, for script
 * focus only, so the keyboard user lands in the content and not on the page.
 */
function focusContent(root: HTMLElement): void {
  const own = root.getAttribute("tabindex");
  const target =
    own !== null && own !== "-1"
      ? root
      : root.querySelector<HTMLElement>('[tabindex]:not([tabindex="-1"])');
  if (target) {
    target.focus({ preventScroll: true });
    return;
  }
  root.setAttribute("tabindex", "-1");
  root.focus({ preventScroll: true });
}

export interface ViewFind {
  open: boolean;
  query: string;
  mode: LiteralSearchMode;
  /** 1-based ordinal of the current match, or 0 when there is none. */
  ordinal: number;
  total: number;
  valid: boolean;
  setQuery: (query: string) => void;
  setMode: (mode: LiteralSearchMode) => void;
  step: (delta: 1 | -1) => void;
  close: () => void;
}

/**
 * @param containerRef the element whose shown text is searched.
 * @param tabId the tab that owns the panel state (EFR-FR-DTSD), or null outside a tab.
 * @param content changes whenever the view shows other content or another
 *   rendering, so the text is read again (EFR-FR-LJZV). Changes the view makes
 *   to its own DOM are seen without it.
 * @param skip a selector for chrome inside the container that is not text of
 *   the document (see `readViewText`).
 */
export function useViewFind(
  containerRef: RefObject<HTMLElement | null>,
  tabId: string | null,
  content: unknown,
  skip?: string,
): ViewFind {
  const state = useViewFindState(tabId);
  const open = tabId !== null && state.form === "find";

  // EFR-FR-LJZV: a change of the view's DOM (a load, a mode switch, a re-read)
  // asks for the text again.
  const [domVersion, setDomVersion] = useState(0);
  useEffect(() => {
    const root = containerRef.current;
    if (!open || !root || typeof MutationObserver === "undefined") return;
    const observer = new MutationObserver(() => setDomVersion((v) => v + 1));
    observer.observe(root, { childList: true, subtree: true, characterData: true });
    return () => observer.disconnect();
  }, [open, containerRef, content]);

  const [index, setIndex] = useState<ViewTextIndex>(EMPTY_VIEW_TEXT);
  // A passive effect rather than a layout effect: the band renders before the
  // content it searches, so in the layout phase the content's ref is not yet
  // attached, and a tab that mounts with its panel open would read no text.
  useEffect(() => {
    const root = containerRef.current;
    const next = open && root ? readViewText(root, skip) : EMPTY_VIEW_TEXT;
    setIndex((prev) =>
      prev.text === next.text && prev.segments.length === next.segments.length &&
      prev.segments.every((s, i) => s.node === next.segments[i].node)
        ? prev
        : next,
    );
  }, [open, containerRef, content, domVersion, skip]);

  const targets = useMemo<FindTarget[]>(() => [{ id: "body", text: index.text }], [index]);
  const engine = useFind(targets, state.query, state.mode, open);

  // EFR-FR-NBQV: every match highlighted, the current one distinctly.
  useEffect(() => {
    if (!open || engine.matches.length === 0) return;
    const api = highlightApi();
    if (!api) {
      if (!missingApiLogged) {
        missingApiLogged = true;
        logDebug(["frontend"], "view find draws no highlight: the web view has no highlight API", {});
      }
      return;
    }
    const others: Range[] = [];
    let current: Range | null = null;
    let dropped = 0;
    engine.matches.forEach((m, i) => {
      const range = rangeOf(index, m.start, m.end);
      if (!range) {
        dropped += 1;
        return;
      }
      if (i === engine.current) current = range;
      else others.push(range);
    });
    if (dropped > 0) {
      // Counts only: the matched text is the author's content.
      logDebug(["frontend"], "view find could not paint some matches", {
        matches: engine.matches.length,
        dropped,
      });
    }
    const all = new api.Highlight(...others);
    const cur = new api.Highlight(...(current ? [current] : []));
    api.registry.set(VIEW_FIND_HIGHLIGHT, all);
    api.registry.set(VIEW_FIND_HIGHLIGHT_CURRENT, cur);
    return () => {
      // Remove only what this view drew, so a view that drew after it keeps its own.
      if (api.registry.get(VIEW_FIND_HIGHLIGHT) === all) api.registry.delete(VIEW_FIND_HIGHLIGHT);
      if (api.registry.get(VIEW_FIND_HIGHLIGHT_CURRENT) === cur) {
        api.registry.delete(VIEW_FIND_HIGHLIGHT_CURRENT);
      }
    };
  }, [open, engine.matches, engine.current, index]);

  // EFR-FR-NBQV: opening, a query or mode change, and a step bring the current
  // match into view. A change of the content alone does not move the view.
  //
  // A request stays live while the engine settles (a new query re-anchors the
  // current match a render later), so the view follows the match it lands on.
  // A change of the content after the view had text ends the request, so the
  // re-anchoring that the content change causes scrolls nothing.
  const reveal = useRef({
    live: false,
    force: false,
    intent: null as string | null,
    index: EMPTY_VIEW_TEXT,
    shown: null as string | null,
  });
  const intent = `${state.query}\u0000${state.mode}`;
  useEffect(() => {
    const r = reveal.current;
    if (!open) {
      r.live = false;
      r.intent = null;
      r.index = EMPTY_VIEW_TEXT;
      r.shown = null;
      return;
    }
    if (r.intent !== intent) {
      r.intent = intent;
      r.live = true;
      r.shown = null;
    } else if (r.index !== index && r.index.text !== "") {
      r.live = false;
    }
    r.index = index;
    const m = engine.currentMatch;
    if (!r.live || !m) return;
    const key = `${m.start}:${m.end}`;
    if (!r.force && r.shown === key) return;
    r.force = false;
    r.shown = key;
    const range = rangeOf(index, m.start, m.end);
    if (range) revealRange(range);
  }, [open, intent, index, engine.currentMatch]);

  // EFR-FR-DPZH: closing — by the close control, Escape, or ⌘F — returns focus
  // to the view's content.
  const wasOpen = useRef(open);
  useEffect(() => {
    const root = containerRef.current;
    if (wasOpen.current && !open && root) focusContent(root);
    wasOpen.current = open;
  }, [open, containerRef]);

  return {
    open,
    query: state.query,
    mode: state.mode,
    ordinal: engine.current + 1,
    total: engine.matches.length,
    valid: engine.valid,
    setQuery: (query) => tabId !== null && patchViewFind(tabId, { query }),
    setMode: (mode) => tabId !== null && patchViewFind(tabId, { mode }),
    step: (delta) => {
      // EFR-FR-NBQV: a step is a request of the author, so the view follows it.
      reveal.current.live = true;
      reveal.current.force = true;
      engine.step(delta);
    },
    close: () => {
      if (tabId !== null) patchViewFind(tabId, { form: null });
    },
  };
}
