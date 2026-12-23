import { useEffect, useSyncExternalStore } from "react";

import type { SpecMapSessionStore } from "../../state/specMap/session";
import type { Discussion } from "../../types";

/**
 * SMP-FR-VCEU: when a route revealed a Map thread, the column that holds the
 * threads finds it, and the session then asks for the issue view of its item.
 */
export function useThreadReveal(store: SpecMapSessionStore, threads: readonly Discussion[]): void {
  useSyncExternalStore(store.subscribe, store.getVersion);
  const reveal = store.snapshot().threadReveal;
  const thread = reveal === null ? undefined : threads.find((t) => t.id === reveal.threadId);
  useEffect(() => {
    if (thread) store.resolveThreadReveal(thread);
  }, [store, thread]);
}
