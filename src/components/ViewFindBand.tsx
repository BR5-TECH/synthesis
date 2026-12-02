/**
 * EFR-FR-SROU / EFR-FR-DPZH: the view Find panel of a read-only view — the Find
 * panel without its replacement row, in a band directly above the view's
 * content. It renders nothing while the panel is closed.
 *
 * The band is part of the tab's own chrome, like the Editor's band
 * (EFR-FR-AVML): it takes no part in the overlay rule of SNV-FR-56.
 */
import type { RefObject } from "react";
import { FindPanel } from "./FindPanel";
import { useScopedTabId } from "../hooks/useRememberedScroll";
import { useViewFind } from "../hooks/useViewFind";

export interface ViewFindBandProps {
  /** The element whose shown text the panel searches (EFR-FR-NGUE). */
  containerRef: RefObject<HTMLElement | null>;
  /** Changes whenever the view shows other content or another rendering (EFR-FR-LJZV). */
  content: unknown;
  /** The tab that owns the panel state; the enclosing tab when absent. */
  tabId?: string;
  /** A selector for chrome inside the container that is not the document's text. */
  skip?: string;
  className?: string;
}

export function ViewFindBand({ containerRef, content, tabId, skip, className }: ViewFindBandProps) {
  const scoped = useScopedTabId();
  const find = useViewFind(containerRef, tabId ?? scoped, content, skip);
  if (!find.open) return null;
  return (
    <div
      className={className ? `view-find-band ${className}` : "view-find-band"}
      data-testid="view-find-band"
      data-view-find-skip
    >
      <FindPanel
        form="find"
        query={find.query}
        mode={find.mode}
        ordinal={find.ordinal}
        total={find.total}
        valid={find.valid}
        focus="query"
        onQueryChange={find.setQuery}
        onModeChange={find.setMode}
        onStep={find.step}
        onClose={find.close}
      />
    </div>
  );
}
