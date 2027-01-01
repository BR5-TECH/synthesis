/**
 * The page view of the rich surface (`PGV-page-view.md`).
 *
 * The document stays one ProseMirror surface. Where a page ends, a **gap**
 * stands in the text: a decoration that is as tall as the rest of the page, the
 * bottom margin, the band of field, and the top margin of the next page. No
 * node is added, so the file, the undo history, Find, and the comments do not
 * know about the pages (PGV-FR-VHEG).
 *
 * A layout of the pages hides the gaps, reads the plain flow, and shows the new
 * gaps, all before the next paint. So its result does not depend on the gaps
 * that were there, and it is always the same for the same document.
 */
import { Extension } from "@tiptap/react";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import type { Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { EditorView } from "@tiptap/pm/view";
import type { Node as PMNode } from "@tiptap/pm/model";

import { logDebug, logWarn } from "../../logging";
import { DIAGRAM_LAYOUT_EVENT } from "../markdownMermaid";
import { moveOverBreak, selectBesideBreak } from "./caret";
import { PAGE_BAND_PX, textHeight, type PageGeometry } from "./geometry";
import { measureBlocks } from "./measure";
import { paginate } from "./paginate";

/** One gap: where it stands, and what it paints. Lengths in pixels. */
export interface PageGap {
  pos: number;
  height: number;
  /** The distance from the top of the gap to the band of field. */
  band: number;
  left: number;
  /** The columns of the table that the gap stands in, between two rows, or 0. */
  columns: number;
  /** The number of the page that ends here. */
  page: number;
}

export interface PageViewState {
  /** The page, or null while the page view is off. */
  page: PageGeometry | null;
  gaps: readonly PageGap[];
  pages: number;
}

type PageViewMeta =
  | { type: "page"; page: PageGeometry | null }
  | { type: "layout"; gaps: PageGap[]; pages: number };

const OFF: PageViewState = { page: null, gaps: [], pages: 1 };

export const pageViewKey = new PluginKey<PageViewState>("synthesisPageView");

/** Hides the gaps while the plain flow is read. */
const MEASURING_CLASS = "pv-measuring";
/** The height of all pages, for the last page (PGV-FR-IQWV). */
const TOTAL_PROPERTY = "--pv-total";

/** The space that stays between the caret and the edge of the view. */
const CARET_ROOM_PX = 24;

const pageText = (page: number, pages: number) => `${page} of ${pages}`;

function gapElement(gap: PageGap, pages: number): HTMLElement {
  const inner = document.createElement("span");
  inner.className = "pv-gap__page";
  inner.style.left = `${-gap.left}px`;
  inner.style.setProperty("--pv-gap-band", `${gap.band}px`);
  // PGV-FR-NOMS: the number is generated content, so no selection, copy, or
  // search finds it.
  inner.dataset.page = pageText(gap.page, pages);
  const element = document.createElement(gap.columns > 0 ? "tr" : "span");
  element.className = gap.columns > 0 ? "pv-gap pv-gap--row" : "pv-gap";
  element.contentEditable = "false";
  element.setAttribute("aria-hidden", "true");
  if (gap.columns > 0) {
    const cell = document.createElement("td");
    cell.colSpan = gap.columns;
    cell.style.height = `${gap.height}px`;
    cell.appendChild(inner);
    element.appendChild(cell);
  } else {
    element.style.height = `${gap.height}px`;
    element.appendChild(inner);
  }
  return element;
}

function lastNumberElement(pages: number): HTMLElement {
  const element = document.createElement("span");
  element.className = "pv-last";
  element.contentEditable = "false";
  element.setAttribute("aria-hidden", "true");
  element.dataset.page = pageText(pages, pages);
  return element;
}

function decorations(doc: PMNode, state: PageViewState): DecorationSet | null {
  const { page, gaps, pages } = state;
  if (!page) return null;
  const widgets = gaps
    .filter((gap) => gap.pos >= 0 && gap.pos <= doc.content.size)
    .map((gap) =>
      Decoration.widget(gap.pos, () => gapElement(gap, pages), {
        // Before the caret, so text typed at the break goes on the next page.
        side: -1,
        ignoreSelection: true,
        marks: [],
        key: [gap.page, pages, gap.height, gap.band, gap.left, gap.columns, page.width].join(":"),
      }),
    );
  widgets.push(
    Decoration.widget(doc.content.size, () => lastNumberElement(pages), {
      side: 1,
      ignoreSelection: true,
      key: `last:${pages}`,
    }),
  );
  return DecorationSet.create(doc, widgets);
}

function sameGaps(a: readonly PageGap[], b: readonly PageGap[]): boolean {
  return (
    a.length === b.length &&
    a.every((gap, index) => {
      const other = b[index];
      return (
        gap.pos === other.pos &&
        gap.page === other.page &&
        gap.columns === other.columns &&
        Math.abs(gap.height - other.height) < 0.5 &&
        Math.abs(gap.band - other.band) < 0.5 &&
        Math.abs(gap.left - other.left) < 0.5
      );
    })
  );
}

/** The gaps of the document as it is laid out now (PGV-FR-HVRC). */
function layOut(view: EditorView, page: PageGeometry): { gaps: PageGap[]; pages: number } {
  const blocks = measureBlocks(view, page.scale);
  const pitch = page.height + page.band;
  const { breaks, pages } = paginate(blocks, { text: textHeight(page), pitch });
  let added = 0;
  const gaps = breaks.map((at): PageGap => {
    const block = blocks[at.block];
    /** Where the text at the break is on screen, from the top of the text of page 1. */
    const top = at.at + added;
    const height = Math.max(0, at.page * pitch - top);
    added += height;
    const lead = at.line === 0 ? block.lead : 0;
    return {
      pos: at.line === 0 ? block.before : block.lineStart(at.line),
      height,
      band: at.page * pitch - page.top - page.band - (top - lead),
      left: block.left(at.line),
      columns: at.line === 0 ? block.columns : 0,
      page: at.page,
    };
  });
  return { gaps, pages };
}

/** Sends a change of the view that is no edit (PGV-FR-VHEG). */
function dispatch(view: EditorView, meta: PageViewMeta): void {
  const tr: Transaction = view.state.tr.setMeta(pageViewKey, meta);
  view.dispatch(tr.setMeta("addToHistory", false));
}

/** How far the caret is outside the view, in pixels: below is positive. */
function caretOutside(view: EditorView, scroller: HTMLElement): number {
  const box = scroller.getBoundingClientRect();
  const caret = view.coordsAtPos(view.state.selection.head);
  if (caret.bottom > box.bottom) return caret.bottom - box.bottom;
  return caret.top < box.top ? caret.top - box.top : 0;
}

/**
 * PGV-FR-YKUE: run `layout`, and keep the caret in view when it was in view.
 * The editor scrolled to the caret of an edit before the breaks moved.
 */
function keepCaretInView(view: EditorView, layout: () => void): void {
  const scroller = view.dom.closest<HTMLElement>(".editor");
  const inView = scroller !== null && view.hasFocus() && caretOutside(view, scroller) === 0;
  layout();
  if (!inView) return;
  const outside = caretOutside(view, scroller);
  if (outside !== 0) scroller.scrollTop += outside + Math.sign(outside) * CARET_ROOM_PX;
}

/** Lay out the pages now. Does nothing while the page view is off. */
export function layOutPages(view: EditorView): void {
  const state = pageViewKey.getState(view.state);
  const host = view.dom.parentElement;
  // A layout during a composition would end it. `compositionend` schedules the
  // layout that this one leaves out.
  if (!state?.page || !host || view.composing) return;
  const scroller = host.closest<HTMLElement>(".editor");
  const scrolled = scroller?.scrollTop ?? 0;
  let next = { gaps: [] as PageGap[], pages: 1 };
  host.classList.add(MEASURING_CLASS);
  try {
    next = layOut(view, state.page);
  } catch (error) {
    // PGV-FR-PNKA: the text shows with no page breaks.
    logWarn(["frontend"], "the pages of a document were not laid out", {
      error: error instanceof Error ? error.name : typeof error,
    });
  } finally {
    host.classList.remove(MEASURING_CLASS);
  }
  const { page } = state;
  const total = next.pages * (page.height + page.band) - page.band;
  host.style.setProperty(TOTAL_PROPERTY, `${total}px`);
  if (next.pages !== state.pages || !sameGaps(next.gaps, state.gaps)) {
    if (next.pages !== state.pages) {
      logDebug(["frontend"], "the page count of a document changed", { pages: next.pages });
    }
    dispatch(view, { type: "layout", ...next });
  }
  // The plain flow is shorter, so the browser can have moved the scroller.
  if (scroller && scroller.scrollTop !== scrolled) scroller.scrollTop = scrolled;
}

/** Show the document on `page`, or as one sheet when it is null. */
export function setPageGeometry(view: EditorView, page: PageGeometry | null): void {
  dispatch(view, { type: "page", page });
  if (page) layOutPages(view);
  else view.dom.parentElement?.style.removeProperty(TOTAL_PROPERTY);
}

export const PageView = Extension.create({
  name: "pageView",

  addProseMirrorPlugins() {
    return [
      new Plugin<PageViewState>({
        key: pageViewKey,
        state: {
          init: () => OFF,
          apply(tr, value) {
            const meta = tr.getMeta(pageViewKey) as PageViewMeta | undefined;
            if (meta?.type === "page") {
              return meta.page ? { ...value, page: meta.page } : OFF;
            }
            if (meta?.type === "layout") {
              return { ...value, gaps: meta.gaps, pages: meta.pages };
            }
            if (!tr.docChanged || value.gaps.length === 0) return value;
            // The gaps follow an edit until the next layout.
            const gaps = value.gaps.flatMap((gap) => {
              const mapped = tr.mapping.mapResult(gap.pos, -1);
              return mapped.deletedAcross ? [] : [{ ...gap, pos: mapped.pos }];
            });
            return { ...value, gaps };
          },
        },
        props: {
          decorations(state) {
            const value = pageViewKey.getState(state);
            return value ? decorations(state.doc, value) : null;
          },
          handleDOMEvents: {
            mousedown(view, event) {
              const target = event.target instanceof Element ? event.target : null;
              const element = target?.closest<HTMLElement>(".pv-gap");
              if (!element || event.button !== 0) return false;
              const index = [...view.dom.querySelectorAll(".pv-gap")].indexOf(element);
              const gap = pageViewKey.getState(view.state)?.gaps[index];
              if (!gap) return false;
              event.preventDefault();
              const middle = gap.band + PAGE_BAND_PX / 2;
              const above = event.clientY - element.getBoundingClientRect().top <= middle;
              selectBesideBreak(view, gap.pos, above, event.clientX, event.shiftKey);
              return true;
            },
          },
          handleKeyDown(view, event) {
            const gaps = pageViewKey.getState(view.state)?.gaps ?? [];
            return gaps.length > 0 && moveOverBreak(view, event, gaps.map((gap) => gap.pos));
          },
        },
        view(view) {
          let frame: number | null = null;
          /** The next layout follows an edit, and not a picture or a resize. */
          let edited = false;
          // PGV-FR-GAHP: at most one layout for each frame.
          const schedule = () => {
            if (frame !== null || !pageViewKey.getState(view.state)?.page) return;
            frame = requestAnimationFrame(() => {
              frame = null;
              const follow = edited;
              edited = false;
              if (view.isDestroyed) return;
              if (follow) keepCaretInView(view, () => layOutPages(view));
              else layOutPages(view);
            });
          };
          const afterComposition = () => setTimeout(() => !view.isDestroyed && schedule(), 0);
          const resized =
            typeof ResizeObserver === "undefined" ? null : new ResizeObserver(schedule);
          resized?.observe(view.dom);
          const fonts = typeof document === "undefined" ? undefined : document.fonts;
          fonts?.addEventListener?.("loadingdone", schedule);
          view.dom.addEventListener(DIAGRAM_LAYOUT_EVENT, schedule);
          // A picture that loads can take the free space of the last page, and
          // then the surface keeps its height. `load` does not bubble.
          view.dom.addEventListener("load", schedule, true);
          view.dom.addEventListener("compositionend", afterComposition);
          return {
            update(updated, previous) {
              if (updated.state.doc === previous.doc) return;
              edited = true;
              schedule();
            },
            destroy() {
              if (frame !== null) cancelAnimationFrame(frame);
              resized?.disconnect();
              fonts?.removeEventListener?.("loadingdone", schedule);
              view.dom.removeEventListener(DIAGRAM_LAYOUT_EVENT, schedule);
              view.dom.removeEventListener("load", schedule, true);
              view.dom.removeEventListener("compositionend", afterComposition);
            },
          };
        },
      }),
    ];
  },
});
