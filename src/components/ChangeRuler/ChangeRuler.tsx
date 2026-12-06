/**
 * The change ruler (`../../../specifications/ui/CRL-change-ruler.md`).
 *
 * A column on the right of a scroller, outside it and right of its scrollbar
 * (CRL-FR-AYPU). It shows where the changes are in the whole document and
 * scrolls there on a click. Put it in the same flex row as the scroller, or as
 * a sibling of an element the scroller fills.
 */
import { useEffect, useRef } from "react";

import {
  bandFor,
  markScrollTarget,
  scrollTargetFor,
  toRulerMarks,
  type ChangeElement,
  type ChangeKind,
  type RulerMark,
} from "./measure";
import { useChangeRuler } from "./useChangeRuler";

/** One mark of a ruler in control form (CRL-FR-YKXT). */
export interface RulerControl {
  id: string;
  kind: ChangeKind;
  /** The accessible name the surface gives the mark. */
  label: string;
  focused: boolean;
  lost: boolean;
  /**
   * Where to put the mark, as a fraction of the document, while the surface
   * draws no element for it.
   */
  fallback: number;
}

/** The height of a focused control mark in the stylesheet. */
export const CONTROL_MARK_PX = 10;

function scrollTo(scroller: HTMLElement, top: number) {
  if (typeof scroller.scrollTo === "function") scroller.scrollTo({ top });
  else scroller.scrollTop = top;
}

export function ChangeRuler({
  getScroller,
  collect,
  watch,
  enabled = true,
  controls,
  onSelect,
  label,
  testId = "change-ruler",
}: {
  getScroller: () => HTMLElement | null;
  collect: (scroller: HTMLElement) => ChangeElement[];
  /** A value whose change means the scroller can be another element. */
  watch?: unknown;
  enabled?: boolean;
  /** Present for the control form: one button for each item. */
  controls?: readonly RulerControl[];
  /** A click on a control mark does this in place of the scroll. */
  onSelect?: (id: string) => void;
  /** The accessible name of the group of controls. */
  label?: string;
  testId?: string;
}) {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const { geometry, remeasure } = useChangeRuler({
    rootRef,
    getScroller,
    collect,
    watch,
    enabled,
  });
  const { runs, scrollTop, scrollHeight, clientHeight, trackTop } = geometry;
  const trackHeight = clientHeight;
  const pointerMarks = toRulerMarks(runs, scrollHeight, trackHeight);
  const visible = enabled && (controls ? controls.length > 0 : runs.length > 0);

  // The track's top is read off the ruler's own box, which has none while the
  // ruler is hidden: measure once more when it shows.
  useEffect(() => {
    if (visible) remeasure();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [visible]);

  const band = bandFor(scrollTop, clientHeight, scrollHeight, trackHeight);

  const onTrackClick = (event: React.MouseEvent<HTMLDivElement>) => {
    const scroller = getScroller();
    if (!scroller) return;
    const target = event.target as Element;
    if (target.closest("button")) return;
    const mark = target.closest<HTMLElement>("[data-ruler-mark]");
    if (mark) {
      // CRL-FR-FKPQ: to the start of the run, with headroom above it.
      const at = Number(mark.dataset.contentTop);
      scrollTo(scroller, markScrollTarget(at, scroller.scrollHeight, scroller.clientHeight));
      return;
    }
    // CRL-FR-BISG: the clicked place goes to the middle of the visible part.
    const y = event.clientY - event.currentTarget.getBoundingClientRect().top;
    scrollTo(
      scroller,
      scrollTargetFor(y, scroller.clientHeight, scroller.scrollHeight, scroller.clientHeight),
    );
  };

  const controlMarks = controls?.map((control) => {
    const run = pointerMarks.find((mark) => mark.id === control.id);
    const placed: RulerMark = run ?? {
      top: Math.max(0, Math.min(1, control.fallback)) * trackHeight,
      height: 0,
      kind: control.kind,
      contentTop: Math.max(0, Math.min(1, control.fallback)) * scrollHeight,
    };
    // The control marks are drawn taller than a pointer mark: keep the
    // tallest of them on the track.
    const top = Math.max(0, Math.min(placed.top, trackHeight - CONTROL_MARK_PX));
    return { control, placed: { ...placed, top } };
  });

  return (
    <div
      ref={rootRef}
      className="change-ruler"
      data-testid={testId}
      data-form={controls ? "controls" : "pointer"}
      data-empty={visible ? undefined : "true"}
      {...(controls && visible
        ? { role: "group", "aria-label": label }
        : { "aria-hidden": true })}
    >
      <div
        className="change-ruler__track"
        style={{ top: trackTop, height: trackHeight }}
        onClick={onTrackClick}
      >
        {band.height > 0 && (
          <div
            className="change-ruler__band"
            data-testid={`${testId}-band`}
            style={{ top: band.top, height: band.height }}
          />
        )}
        {controlMarks
          ? controlMarks.map(({ control, placed }) => (
              <button
                key={control.id}
                type="button"
                className="change-ruler__mark change-ruler__mark--control"
                data-kind={control.kind}
                data-focused={control.focused}
                data-lost={control.lost}
                style={{ top: placed.top, height: placed.height || undefined }}
                aria-label={control.label}
                aria-current={control.focused}
                title={control.label}
                onClick={() => onSelect?.(control.id)}
              />
            ))
          : pointerMarks.map((mark, index) => (
              <span
                key={index}
                className="change-ruler__mark"
                data-ruler-mark=""
                data-kind={mark.kind}
                data-content-top={mark.contentTop}
                style={{ top: mark.top, height: mark.height }}
              />
            ))}
      </div>
    </div>
  );
}
