/**
 * MIV-FR-BYHD: the splitter before the discussion column of the issue view.
 * The column has a width in pixels, so the text column takes each change of
 * the width of the window. The arrow keys move it, as the pointer does.
 */
import { useEffect, useRef, useState, type RefObject } from "react";

import { clampDiscussionWidth, ISSUE_DISCUSSION_WIDTH } from "../../../state/specMap/issueColumns";

/** How far one arrow key moves the splitter, in pixels. */
const STEP = 16;

export function WidthSplitter({
  width,
  onChange,
  boundsRef,
}: {
  width: number;
  onChange: (width: number) => void;
  /** The element whose trailing edge the column stands at. */
  boundsRef: RefObject<HTMLElement | null>;
}) {
  const [dragging, setDragging] = useState(false);
  const latest = useRef(onChange);
  latest.current = onChange;
  useEffect(() => {
    if (!dragging) return;
    const move = (e: PointerEvent) => {
      const bounds = boundsRef.current?.getBoundingClientRect();
      if (!bounds || bounds.width <= 0) return;
      e.preventDefault();
      latest.current(clampDiscussionWidth(bounds.right - e.clientX));
    };
    const end = () => setDragging(false);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    return () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
    };
  }, [dragging, boundsRef]);
  return (
    <div
      className="dds-splitter miv-splitter"
      role="separator"
      tabIndex={0}
      aria-label="Resize the discussion column"
      aria-orientation="vertical"
      aria-valuemin={ISSUE_DISCUSSION_WIDTH.min}
      aria-valuemax={ISSUE_DISCUSSION_WIDTH.max}
      aria-valuenow={width}
      aria-valuetext={`Discussion ${width} pixels`}
      data-dragging={dragging}
      data-testid="miv-splitter"
      onPointerDown={(e) => {
        e.preventDefault();
        setDragging(true);
      }}
      onKeyDown={(e) => {
        const next =
          e.key === "ArrowLeft"
            ? width + STEP
            : e.key === "ArrowRight"
              ? width - STEP
              : e.key === "Home"
                ? ISSUE_DISCUSSION_WIDTH.max
                : e.key === "End"
                  ? ISSUE_DISCUSSION_WIDTH.min
                  : null;
        if (next === null) return;
        e.preventDefault();
        onChange(clampDiscussionWidth(next));
      }}
    >
      <span className="dds-splitter__grip" aria-hidden="true" />
    </div>
  );
}
