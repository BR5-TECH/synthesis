/**
 * Where the time of a pass went: one block for each call
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-CKGK,
 * GLW-FR-HSFF).
 */

import { useLayoutEffect, useMemo, useRef, useState } from "react";

import {
  blockCall,
  blockKeys,
  blockName,
  durationLabel,
  spanLabel,
  stripBlocks,
} from "../../state/graduation";
import { useNow } from "../../hooks/useNow";
import type { GraduationLogOutline, GraduationLogSpan } from "../../types";
import { shortClockOf } from "./logRows";

/** The width of the strip in the window at its full size. */
const FULL_WIDTH_PX = 850;
/** A block that is narrower than this has no room for a word. */
const LABEL_MIN_PX = 48;

export function TimeStrip({
  outline,
  live,
  onOpenCall,
}: {
  outline: GraduationLogOutline | null;
  live: boolean;
  onOpenCall: (span: GraduationLogSpan) => void;
}) {
  const strip = useRef<HTMLDivElement | null>(null);
  const [width, setWidth] = useState(FULL_WIDTH_PX);
  const nowMs = useNow(live);
  const shown = Boolean(outline?.startedAt) && (outline?.spans.length ?? 0) > 0;

  useLayoutEffect(() => {
    const measure = () => {
      const measured = strip.current?.clientWidth ?? 0;
      if (measured > 0) setWidth(measured);
    };
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [shown]);

  const blocks = useMemo(() => stripBlocks(outline, nowMs, width), [outline, nowMs, width]);
  const keys = blockKeys(blocks);
  if (!shown || !outline?.startedAt) return null;
  return (
    <div className="glw__strip" data-testid="glw-strip">
      <div className="glw__strip-blocks" ref={strip} role="group" aria-label="Where the time went">
        {blocks.map((block, at) => {
          const name = blockName(block);
          const wide = block.widthPx >= LABEL_MIN_PX;
          const call = blockCall(block);
          return (
            <button
              key={keys[at]}
              type="button"
              className="glw__block"
              data-outcome={block.outcome}
              title={name}
              aria-label={name}
              style={{
                left: `${(block.leftPx / width) * 100}%`,
                width: `${(block.widthPx / width) * 100}%`,
              }}
              onClick={() => onOpenCall(call)}
            >
              {wide &&
                (block.spans.length === 1
                  ? `${spanLabel(call)} ${durationLabel(block.ownMs)}`
                  : `${block.spans.length} calls`)}
            </button>
          );
        })}
      </div>
      <div className="t-meta glw__strip-ends">
        <span>{shortClockOf(outline.startedAt)}</span>
        <span>
          {live
            ? `now ${shortClockOf(new Date(nowMs).toISOString())}`
            : shortClockOf(outline.endedAt ?? "")}
        </span>
      </div>
    </div>
  );
}
