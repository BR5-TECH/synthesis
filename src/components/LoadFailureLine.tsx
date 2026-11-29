/**
 * One line that says a read failed, with a **Retry** control that reads again
 * (for example `CMT-comments.md` CMT-FR-ESNG, CMT-FR-ZZSU,
 * `ACT-action-control.md` ACT-FR-KWTE, `SET-project-settings.md` SET-FR-XEAU).
 *
 * It stands where the surface would show its content or its empty state, so a
 * failed read never looks like an empty one. It uses the failure text and the
 * small Retry button that the other failure lines of the shell use.
 */
import { useEffect, useRef } from "react";

import { modalFocusables } from "../hooks/useModalFocus";

/** How many containers up from the line the surface can be. */
const SURFACE_DEPTH = 4;

/**
 * Keeps the focus in the surface after a Retry that succeeded. The line goes
 * away with its Retry button, so the focus goes to the first control of the
 * nearest container that is still in the document and has one. With no such
 * control, the nearest container itself takes the focus.
 */
function keepFocusIn(ancestors: readonly HTMLElement[]): void {
  const active = document.activeElement;
  const lost = !active || active === document.body || !active.isConnected;
  if (!lost) return;
  const regions = ancestors.filter((el) => el.isConnected);
  if (regions.length === 0) return;
  for (const region of regions) {
    const first = modalFocusables(region)[0];
    if (first) {
      first.focus();
      return;
    }
  }
  const region = regions[0];
  if (!region.hasAttribute("tabindex")) region.setAttribute("tabindex", "-1");
  region.focus();
}

export function LoadFailureLine({
  line,
  onRetry,
  testId,
}: {
  /** The sentence that says what could not be read. */
  line: string;
  onRetry: () => void;
  testId?: string;
}) {
  const lineRef = useRef<HTMLDivElement>(null);
  /** The containers of the line, read when a Retry with the focus was used. */
  const retriedFrom = useRef<HTMLElement[] | null>(null);

  useEffect(
    () => () => {
      if (retriedFrom.current) keepFocusIn(retriedFrom.current);
    },
    [],
  );

  return (
    <div className="load-failure" role="alert" data-testid={testId} ref={lineRef}>
      <span className="picker-error load-failure__line">✗ {line}</span>
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        onClick={(e) => {
          const ancestors: HTMLElement[] = [];
          if (document.activeElement === e.currentTarget) {
            // A few levels only: a container far up is not the surface of
            // the line any more.
            let el = lineRef.current?.parentElement;
            while (el && el !== document.body && ancestors.length < SURFACE_DEPTH) {
              ancestors.push(el);
              el = el.parentElement;
            }
          }
          retriedFrom.current = ancestors.length > 0 ? ancestors : null;
          onRetry();
        }}
      >
        Retry
      </button>
    </div>
  );
}
