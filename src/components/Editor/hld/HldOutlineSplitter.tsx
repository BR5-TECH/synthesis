/**
 * The splitter of the HLD outline pane (`HLE-hld-editor.md` HLE-FR-KQDM,
 * HLE-FR-VWTB, HLE-FR-CNSY, HLE-FR-ZXNE, HLE-FR-PHJC): the hook that holds the
 * width, and the separator that the author drags or moves with the keys.
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { RefObject } from "react";

import { logError, logInfo } from "../../../logging";
import { loadAppPreferences, patchAppPreferences, peekAppPreferences } from "../../../state/appPreferences";
import {
  clampOutlineWidth,
  isStacked,
  MIN_OUTLINE_WIDTH,
  outlineMaxFor,
  outlineWidthForDrag,
  outlineWidthForKey,
  storedOutlineWidth,
} from "./outlineWidth";

export interface OutlineWidth {
  /** The width that the outline shows, within the bounds of the layout. */
  width: number;
  /** The width of the layout, or 0 before it is known. */
  layoutWidth: number;
  /** The widest width that the layout allows now. */
  max: number;
  /** Whether the layout stacks the outline above the document. */
  stacked: boolean;
  /** Whether a drag runs now. */
  dragging: boolean;
  /** Show a width while a drag runs. `null` ends the preview. */
  preview: (next: number | null) => void;
  /** Keep a width, and save it. */
  persist: (next: number) => void;
}

/**
 * The width of the outline. It is read at the start (HLE-FR-ZXNE) and written
 * only when a gesture ends. The layout width follows the element of the
 * layout (HLE-FR-CNSY).
 */
export function useOutlineWidth(layoutRef: RefObject<HTMLElement | null>): OutlineWidth {
  const [stored, setStored] = useState(() => storedOutlineWidth(peekAppPreferences()?.hldOutlineWidthPx));
  const [dragWidth, setDragWidth] = useState<number | null>(null);
  const [layoutWidth, setLayoutWidth] = useState(0);
  /** Whether the author has set the width since this mounted. */
  const touched = useRef(false);

  useLayoutEffect(() => {
    const el = layoutRef.current;
    if (!el) return;
    const measure = () => setLayoutWidth(el.getBoundingClientRect().width);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [layoutRef]);

  useEffect(() => {
    let live = true;
    void loadAppPreferences().then((prefs) => {
      // A width that the author set while the record loaded is the newer one.
      if (live && !touched.current) setStored(storedOutlineWidth(prefs.hldOutlineWidthPx));
    });
    return () => {
      live = false;
    };
  }, []);

  const persist = useCallback((next: number) => {
    touched.current = true;
    setDragWidth(null);
    setStored(next);
    void patchAppPreferences({ hldOutlineWidthPx: next })
      .then(() => {
        logInfo(["frontend"], "the HLD outline width was stored", { widthPx: next });
      })
      .catch(() => {
        logError(["frontend"], "the HLD outline width could not be stored", {});
      });
  }, []);

  return {
    width: clampOutlineWidth(dragWidth ?? stored, layoutWidth),
    layoutWidth,
    max: outlineMaxFor(layoutWidth),
    stacked: isStacked(layoutWidth),
    dragging: dragWidth !== null,
    preview: setDragWidth,
    persist,
  };
}

/** HLE-FR-KQDM, HLE-FR-PHJC: the boundary that the author drags, and the same width by keyboard. */
export function OutlineSplitter({ outline }: { outline: OutlineWidth }) {
  const { width, layoutWidth, max, preview, persist } = outline;
  /** The pointer and the width where the drag began, or `null` while no drag runs. */
  const drag = useRef<{ x: number; width: number } | null>(null);
  /** The width that the last move gave. */
  const dragged = useRef(width);
  // A splitter that leaves while a drag runs (the layout stacks, or the outline
  // hides) ends the drag, so the width of the drag does not stay.
  useEffect(() => () => preview(null), [preview]);
  return (
    <div
      className="hld-splitter"
      role="separator"
      aria-orientation="vertical"
      aria-label="Outline width"
      aria-valuenow={width}
      aria-valuemin={MIN_OUTLINE_WIDTH}
      aria-valuemax={max}
      aria-valuetext={`Outline width ${width} pixels`}
      title="Drag, or use the arrow keys, to set the outline width"
      tabIndex={0}
      data-testid="hld-outline-splitter"
      onPointerDown={(event) => {
        if (event.button !== undefined && event.button !== 0) return;
        drag.current = { x: event.clientX, width };
        dragged.current = width;
        event.currentTarget.setPointerCapture?.(event.pointerId);
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (!start) return;
        const next = outlineWidthForDrag(start.width, start.x, event.clientX, layoutWidth);
        dragged.current = next;
        preview(next);
      }}
      onPointerUp={(event) => {
        const start = drag.current;
        if (!start) return;
        drag.current = null;
        event.currentTarget.releasePointerCapture?.(event.pointerId);
        // A drag that ends at its start width stores nothing.
        if (dragged.current === start.width) preview(null);
        else persist(dragged.current);
      }}
      onPointerCancel={() => {
        if (!drag.current) return;
        // A cancelled drag stores nothing and shows the width before the drag.
        drag.current = null;
        preview(null);
      }}
      onKeyDown={(event) => {
        // A key with a modifier belongs to the browser and to the system.
        if (event.ctrlKey || event.altKey || event.metaKey) return;
        const next = outlineWidthForKey(event.key, width, layoutWidth);
        if (next === null) return;
        event.preventDefault();
        if (next !== width) persist(next);
      }}
    />
  );
}
