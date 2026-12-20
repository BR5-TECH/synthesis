/**
 * What a Factory tab is asked to show when an open focuses it
 * (`CRA-change-request-approval.md` CRA-FR-TSGD, `FRT-factory-run-tab.md`
 * FRT-FR-RMCU): the change request to select, or the view of a run.
 *
 * An open records the request before it opens or focuses the tab, and the
 * tab takes it when it mounts or, where it is open, at once. Each request is
 * taken once.
 */
import { useSyncExternalStore } from "react";

let requests = new Map<string, string>();
let version = 0;
const listeners = new Set<() => void>();

/** Ask the tab of `tabId` to show `value`. */
export function requestTabView(tabId: string, value: string): void {
  requests = new Map(requests).set(tabId, value);
  version += 1;
  for (const listener of listeners) listener();
}

/** The request of the tab, taken. Null where there is none. */
export function takeTabView(tabId: string): string | null {
  const held = requests.get(tabId) ?? null;
  if (held === null) return null;
  const next = new Map(requests);
  next.delete(tabId);
  requests = next;
  return held;
}

/** A counter that moves with each new request, for a tab that is open. */
export function useTabViewVersion(): number {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => version,
  );
}

/** Forget every request. Tests only. */
export function resetTabViewsForTest(): void {
  requests = new Map();
  version = 0;
}
