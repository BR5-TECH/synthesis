/**
 * The fragment discussions of the source surface
 * (`../../../specifications/ui/CMT-comments.md` CMT-FR-02, CMT-FR-05,
 * CMT-FR-06, CMT-FR-28; `DTV-document-text-viewer.md` DTV-FR-GAEL,
 * DTV-FR-ELRU).
 *
 * A source file marks its passages on its source surface, and a selection
 * there opens the Comment affordance. The Document tab does the same on the
 * source surface of a Markdown document, because its discussions stand in
 * both views.
 */
import { useCallback, useMemo, type Dispatch, type RefObject, type SetStateAction } from "react";

import { findNearest } from "../../state/commentAnchors";
import type { EditMode } from "../../state/editHistory";
import type { LayerAnchor } from "./highlight";
import { offsetPoint, type CommentSelection, type PendingSelection } from "./selection";

/** The anchored threads the surface marks: the rail's and the host's. */
interface SourceThread {
  thread: { id: string; resolved: boolean };
  anchor: { start: number; end: number; quote: string } | null;
}

export function useSourceComments(input: {
  mode: EditMode;
  /** Whether this file's passages are marked and commented on its source. */
  onSource: boolean;
  /** Whether any discussion marks are shown on this surface. */
  marksShown: boolean;
  /** No new comment starts while this is true. */
  commentBlocked: boolean;
  identityBlocked: boolean;
  draft: CommentSelection | null;
  sourceText: string;
  threads: readonly SourceThread[];
  focusedThread: string | null;
  sourceRef: RefObject<HTMLTextAreaElement | null>;
  sourceHlRef: RefObject<HTMLElement | null>;
  sourceWrapRef: RefObject<HTMLElement | null>;
  setPendingSelection: Dispatch<SetStateAction<PendingSelection | null>>;
}): { sourceAnchors: LayerAnchor[]; captureSourceSelection: () => void } {
  const {
    mode,
    onSource,
    marksShown,
    commentBlocked,
    identityBlocked,
    draft,
    sourceText,
    threads,
    focusedThread,
    sourceRef,
    sourceHlRef,
    sourceWrapRef,
    setPendingSelection,
  } = input;

  /**
   * CMT-FR-28 on the source surface: the anchored passages, as ranges of the
   * text the textarea holds.
   *
   * An anchor **is** a range of the source (CMT-FR-06), so there is no
   * projection to invert here. The quote is looked up in the buffer by the
   * nearest-occurrence rule that re-anchoring uses. A quote the buffer no
   * longer holds marks nothing, and its thread is still read in the column.
   */
  const sourceAnchors: LayerAnchor[] = useMemo(() => {
    if (mode !== "text" || !onSource || !marksShown) return [];
    const out: LayerAnchor[] = [];
    for (const entry of threads) {
      if (entry.anchor === null || entry.anchor.quote === "") continue;
      const at = findNearest(sourceText, entry.anchor.quote, entry.anchor.start);
      if (at === -1) continue;
      // A resolved thread's passage is no longer under discussion, so it is
      // not marked (CMT-FR-17).
      const mark = !entry.thread.resolved;
      out.push({
        threadId: entry.thread.id,
        start: at,
        end: at + entry.anchor.quote.length,
        focused: mark && entry.thread.id === focusedThread,
        marked: mark,
      });
    }
    // Overlapping anchors would nest on the layer, and the outer one would
    // swallow the measurement of the inner one. Order by start, and drop a
    // span that reaches back into its predecessor, so the anchors stay
    // disjoint, as the tokens and the matches are.
    out.sort((a, b) => a.start - b.start || a.end - b.end);
    const disjoint: LayerAnchor[] = [];
    for (const a of out) {
      const last = disjoint[disjoint.length - 1];
      if (last && a.start < last.end) continue;
      disjoint.push(a);
    }
    return disjoint;
  }, [mode, onSource, marksShown, sourceText, threads, focusedThread]);

  /**
   * CMT-FR-05 on the source surface: a non-empty selection in the textarea
   * shows the affordance that starts a thread over it. The offsets the
   * textarea reports are the anchor, and the quote is the buffer between them.
   */
  const captureSourceSelection = useCallback(() => {
    if (mode !== "text" || !onSource || commentBlocked || identityBlocked) return;
    if (draft) return;
    const el = sourceRef.current;
    if (!el) return;
    const start = el.selectionStart;
    const end = el.selectionEnd;
    const quote = sourceText.slice(start, end);
    if (start === end || quote.trim() === "") {
      setPendingSelection(null);
      return;
    }
    setPendingSelection({
      start,
      end,
      quote,
      // Measured on the layer and placed in the page's box: the layer has the
      // characters laid out, and the page is the parent of the button that
      // does not scroll.
      ...offsetPoint(sourceHlRef.current, end, sourceWrapRef.current),
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, onSource, commentBlocked, identityBlocked, draft, sourceText]);

  return { sourceAnchors, captureSourceSelection };
}
