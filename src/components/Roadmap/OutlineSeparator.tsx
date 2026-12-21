/**
 * RMP-FR-OZFI: the separator between the outline and the text of a feature
 * tab. A drag and the arrow keys move it, on the terms of
 * `DDS-draft-discussion.md` DDS-FR-PNXR; Home and End reach the two ends.
 */
import { useEffect, useRef, useState } from "react";

import { OUTLINE_MAX, OUTLINE_MIN, clampOutline } from "../../state/featureOutline";

/** How far one arrow key moves the separator, in pixels. */
const STEP = 16;

export function OutlineSeparator({
  width,
  onChange,
  boundsRef,
}: {
  width: number;
  onChange: (width: number) => void;
  /** The element whose leading edge the drag is measured from. */
  boundsRef: React.RefObject<HTMLElement | null>;
}) {
  const [dragging, setDragging] = useState(false);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    if (!dragging) return;
    const move = (event: PointerEvent) => {
      event.preventDefault();
      const left = boundsRef.current?.getBoundingClientRect().left;
      if (left === undefined) return;
      onChangeRef.current(clampOutline(event.clientX - left));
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
      className="dds-splitter"
      role="separator"
      tabIndex={0}
      aria-label="Resize the feature outline"
      aria-orientation="vertical"
      aria-valuemin={OUTLINE_MIN}
      aria-valuemax={OUTLINE_MAX}
      aria-valuenow={width}
      aria-valuetext={`Outline ${width} pixels`}
      data-dragging={dragging}
      data-testid="rmp-outline-splitter"
      onPointerDown={(event) => {
        event.preventDefault();
        setDragging(true);
      }}
      onKeyDown={(event) => {
        if (event.key === "ArrowLeft") onChange(clampOutline(width - STEP));
        else if (event.key === "ArrowRight") onChange(clampOutline(width + STEP));
        else if (event.key === "Home") onChange(OUTLINE_MIN);
        else if (event.key === "End") onChange(OUTLINE_MAX);
        else return;
        event.preventDefault();
      }}
    >
      <span className="dds-splitter__grip" aria-hidden="true" />
    </div>
  );
}
