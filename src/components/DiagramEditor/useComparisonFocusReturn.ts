/**
 * DCR-FR-UKMP, DCR-FR-TLXH, EDT-FR-HCWP: where the focus goes when the pop-up
 * or the viewer of a review closes. It goes to the button that opened it, and
 * to the document column where the button is gone because the hunk is decided.
 */
import { useEffect, useRef } from "react";

import type { ComparisonRequest } from "./store";

export function useComparisonFocusReturn(request: ComparisonRequest): void {
  const latest = useRef(request);
  latest.current = request;
  useEffect(
    () => () => {
      const { opener, fallback } = latest.current;
      const target = opener?.isConnected ? opener : fallback?.isConnected ? fallback : null;
      if (!target) return;
      if (target === fallback && !target.hasAttribute("tabindex")) {
        target.setAttribute("tabindex", "-1");
      }
      target.focus({ preventScroll: true });
    },
    [],
  );
}
