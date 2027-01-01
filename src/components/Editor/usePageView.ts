/**
 * The page view of an Editor tab (`PGV-page-view.md`): the choice of the file,
 * the size of its pages, and the part of the document that stays in view.
 */
import { useCallback, useLayoutEffect, useRef } from "react";
import type { Editor as TiptapEditor } from "@tiptap/react";
import type { EditorView } from "@tiptap/pm/view";

import { editorZoomAnchor, getEditorZoom, subscribeEditorZoom } from "../../state/editorZoom";
import { choosePageView, usePageViewChosen } from "../../state/pageView";
import type { EditMode } from "../../state/editHistory";
import { pathOfDocKey } from "../../state/streamDocKey";
import { useDocxMargins } from "../../hooks/useDocxMargins";
import { pageGeometry, pageProperties, pageScale } from "../pageView/geometry";
import { setPageGeometry } from "../pageView/plugin";

/** What the toggle and the surface need of the page view. */
export interface PageViewControls {
  /** The choice of the file. */
  on: boolean;
  /** The surface shows pages now. */
  shown: boolean;
  /** Why the toggle is disabled, or undefined while it is enabled. */
  locked: string | undefined;
  onToggle: () => void;
}

export const PAGES_NEED_RICH_TEXT = "Pages show in rich text only.";
export const PAGES_WAIT_FOR_REVIEW =
  "A proposed change is under review. Decide it to use pages.";

/** A place in the document, and how far below the top of the view it is. */
interface ReadingPlace {
  pos: number;
  offset: number;
}

const scrollerOf = (view: EditorView) => view.dom.closest<HTMLElement>(".editor");

/** The place at the pointer of a pinch, or else at the top of the view. */
function readingPlace(view: EditorView): ReadingPlace | null {
  const scroller = scrollerOf(view);
  if (!scroller || scroller.scrollTop <= 0) return null;
  const box = scroller.getBoundingClientRect();
  const sheet = view.dom.getBoundingClientRect();
  const pinch = editorZoomAnchor();
  const inside =
    pinch !== undefined && pinch.clientY >= box.top && pinch.clientY <= box.bottom;
  const y = inside ? pinch.clientY : box.top + 1;
  try {
    const at = view.posAtCoords({ left: sheet.left + sheet.width / 2, top: y });
    if (!at) return null;
    return { pos: at.pos, offset: view.coordsAtPos(at.pos).top - box.top };
  } catch {
    // The surface has no layout, so there is no place to keep.
    return null;
  }
}

function returnTo(view: EditorView, place: ReadingPlace | null): void {
  const scroller = scrollerOf(view);
  if (!place || !scroller || place.pos > view.state.doc.content.size) return;
  try {
    const top = view.coordsAtPos(place.pos).top - scroller.getBoundingClientRect().top;
    scroller.scrollTop += top - place.offset;
  } catch {
    // The place is gone; the scroller stays where it is.
  }
}

export function usePageView({
  artifactId,
  offered,
  mode,
  reviewing,
  editor,
}: {
  artifactId: string;
  /** PGV-FR-RMHU: the tab shows a Markdown file in an Editor tab. */
  offered: boolean;
  mode: EditMode;
  /** PGV-FR-FWLQ: a proposal waits for a decision. */
  reviewing: boolean;
  editor: TiptapEditor | null;
}): PageViewControls | null {
  // A file of a stream keeps the choice of its path.
  const path = pathOfDocKey(artifactId);
  const on = usePageViewChosen(path);
  const margins = useDocxMargins(offered && on);
  const shown = offered && on && mode === "wysiwyg" && !reviewing;
  /** The place to return to after the switch that the author just made. */
  const placeRef = useRef<ReadingPlace | null>(null);
  const marginsRef = useRef(margins);
  marginsRef.current = margins;
  /** Sets the pages again at their present size, while they show. */
  const followRef = useRef<(() => void) | null>(null);

  useLayoutEffect(() => {
    if (!editor || !shown) return;
    const view = editor.view;
    const scroller = scrollerOf(view);
    const region = scroller?.closest<HTMLElement>(".editor-zoom");
    if (!scroller || !region) return;
    let applied = "";
    const names = new Set<string>();
    const apply = (place: ReadingPlace | null) => {
      const scale = pageScale(getEditorZoom() / 100, scroller.clientWidth);
      const page = pageGeometry(marginsRef.current, scale);
      const properties = pageProperties(page);
      const next = JSON.stringify(properties);
      if (next === applied) return;
      applied = next;
      for (const [name, value] of Object.entries(properties)) {
        names.add(name);
        region.style.setProperty(name, value);
      }
      setPageGeometry(view, page);
      returnTo(view, place);
    };
    apply(placeRef.current);
    placeRef.current = null;
    const follow = () => apply(readingPlace(view));
    followRef.current = follow;
    const stopZoom = subscribeEditorZoom(follow);
    // In the next frame: a change of the size inside the observer starts it again.
    let frame: number | null = null;
    const resized = () => {
      frame ??= requestAnimationFrame(() => {
        frame = null;
        follow();
      });
    };
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(resized);
    observer?.observe(scroller);
    return () => {
      followRef.current = null;
      stopZoom();
      observer?.disconnect();
      if (frame !== null) cancelAnimationFrame(frame);
      names.forEach((name) => region.style.removeProperty(name));
      if (!view.isDestroyed) setPageGeometry(view, null);
    };
  }, [editor, shown]);

  // PGV-FR-KXSD: new margins change the pages in place, so the place stays.
  useLayoutEffect(() => followRef.current?.(), [margins]);

  // The switch to the one sheet: the attribute and the gaps are gone by now.
  useLayoutEffect(() => {
    if (!editor || shown || !placeRef.current) return;
    returnTo(editor.view, placeRef.current);
    placeRef.current = null;
  }, [editor, shown]);

  const onToggle = useCallback(() => {
    placeRef.current = editor ? readingPlace(editor.view) : null;
    choosePageView(path, !on);
  }, [editor, path, on]);

  if (!offered) return null;
  const locked = reviewing
    ? PAGES_WAIT_FOR_REVIEW
    : mode === "text"
      ? PAGES_NEED_RICH_TEXT
      : undefined;
  return { on, shown, locked, onToggle };
}
