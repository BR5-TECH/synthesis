/**
 * DFV-FR-EQOM: the change ruler of a Diff tab
 * (`../../../specifications/ui/CRL-change-ruler.md`).
 *
 * The frame puts the ruler in one row with the body. The ruler measures the
 * element that scrolls in the active mode: the body, or the one scroller of
 * Side-by-side (DFV-FR-13, CRL-FR-HNFO).
 */
import type { ReactNode } from "react";

import { ChangeRuler, collectMarkedElements } from "../ChangeRuler";
import { diffScroller } from "./scrollMemory";

export function DiffRulerFrame({
  bodyRef,
  watch,
  children,
}: {
  bodyRef: React.RefObject<HTMLDivElement | null>;
  /** The active modes, which decide the element that scrolls. */
  watch: string;
  children: ReactNode;
}) {
  return (
    <div className="diff-view__frame">
      {children}
      <ChangeRuler
        getScroller={() => diffScroller(bodyRef.current)}
        collect={collectMarkedElements}
        watch={watch}
        testId="diff-change-ruler"
      />
    </div>
  );
}
