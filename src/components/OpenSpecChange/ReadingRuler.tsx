/**
 * OCW-FR-ZOQJ: the change ruler of the reading pane
 * (`../../../specifications/ui/CRL-change-ruler.md`).
 *
 * The frame puts the ruler in one row with the reading pane. Its runs are the
 * hunks the pane draws and, in Compare with current, the changed rows.
 */
import type { ReactNode } from "react";

import {
  ChangeRuler,
  collectHunkElements,
  collectMarkedElements,
  type ChangeElement,
} from "../ChangeRuler";
import { HUNK_ATTR } from "../DraftDiscussion";

function collectReading(scroller: HTMLElement): ChangeElement[] {
  return [...collectMarkedElements(scroller), ...collectHunkElements(scroller, HUNK_ATTR)];
}

export function ReadingFrame({
  readingRef,
  watch,
  children,
}: {
  readingRef: React.RefObject<HTMLDivElement | null>;
  /** What the pane shows, whose change can replace the pane. */
  watch?: unknown;
  children: ReactNode;
}) {
  return (
    <div className="openspec-change__frame">
      {children}
      <ChangeRuler
        getScroller={() => readingRef.current}
        collect={collectReading}
        watch={watch}
        testId="openspec-change-ruler"
      />
    </div>
  );
}
