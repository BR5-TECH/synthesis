/**
 * TAB-FR-19: the tab strip follows `"project tree changed"` for the removed
 * paths it carries.
 *
 * RNC-FR-SYNC: a file that went while a remote connection was lost sent no event
 * here, so after a reconnection the project index says which open files are gone.
 * The author did not remove them, so a tab with unsaved edits stays
 * (RNU-FR-BACK).
 */
import { useEffect, useRef } from "react";

import * as api from "../../api";
import { onProjectTreeChanged } from "../../events";
import { onResync } from "../../state/resync";

export function useRemovedTabs(
  closeTabsForRemovedPaths: (paths: string[]) => void,
  /** The artifacts of the open tabs that have no unsaved edit. */
  cleanArtifactIds: () => string[],
): void {
  // Held through refs and subscribed once, so the listener is not torn down and
  // rebuilt on every render — the handler closes over live state through the
  // setters it calls rather than through the render it was created in, so a
  // stale identity would be a leak with no upside.
  const closeRef = useRef(closeTabsForRemovedPaths);
  closeRef.current = closeTabsForRemovedPaths;
  const cleanRef = useRef(cleanArtifactIds);
  cleanRef.current = cleanArtifactIds;
  useEffect(() => {
    let stop: (() => void) | null = null;
    let cancelled = false;
    void onProjectTreeChanged((payload) => {
      // `removedPaths` is always sent (ASC-FR-22); the fallback keeps a payload
      // from an older backend from throwing here.
      closeRef.current(payload.removedPaths ?? []);
    }).then((fn) => {
      if (cancelled) fn();
      else stop = fn;
    });
    const stopResync = onResync(() => {
      const open = cleanRef.current();
      if (open.length === 0) return;
      void api
        .existingProjectPaths(open)
        .then((there) => {
          if (cancelled) return;
          // The author can type while the answer is on its way.
          const clean = cleanRef.current();
          const gone = open.filter((path) => !there.includes(path) && clean.includes(path));
          closeRef.current(gone);
        })
        // A read that fails says nothing about a file.
        .catch(() => {});
    });
    return () => {
      cancelled = true;
      stop?.();
      stopResync();
    };
  }, []);
}
