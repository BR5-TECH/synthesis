/**
 * EFR-FR-DTSD: the state of the view Find panel of each tab — whether it is
 * open, its query, and its query mode.
 *
 * A read-only view has no edit session to hold find state (EFR-FR-GBJT holds
 * it for an editable document), so the state lives here, keyed by tab id. The
 * viewport mounts the active tab alone, so the state must outlive the view's
 * component. The shell drops it when the tab leaves the strip. It is memory
 * only.
 */
import { useSyncExternalStore } from "react";
import { createFindState, type FindState } from "./findState";

/** The view Find panel has no replacement row, so its form is `find` or closed. */
export type ViewFindState = Omit<FindState, "replacement" | "form"> & {
  form: "find" | null;
};

const states = new Map<string, ViewFindState>();
const listeners = new Set<() => void>();

function initial(): ViewFindState {
  const { query, mode } = createFindState();
  return { form: null, query, mode };
}

const EMPTY = initial();

function notify(): void {
  for (const listener of [...listeners]) listener();
}

export function viewFindOf(tabId: string): ViewFindState {
  return states.get(tabId) ?? EMPTY;
}

export function patchViewFind(tabId: string, patch: Partial<ViewFindState>): void {
  const next = { ...viewFindOf(tabId), ...patch };
  states.set(tabId, next);
  notify();
}

/**
 * EFR-FR-SOQM: ⌘F opens the panel, and closes it while it is open. Returns the
 * form the panel has afterwards.
 */
export function toggleViewFind(tabId: string): "find" | null {
  const form = viewFindOf(tabId).form === "find" ? null : "find";
  patchViewFind(tabId, { form });
  return form;
}

/** EFR-FR-DTSD: forget the state of every tab that left the strip. */
export function pruneViewFind(openTabIds: ReadonlySet<string>): void {
  let changed = false;
  for (const id of [...states.keys()]) {
    if (!openTabIds.has(id)) {
      states.delete(id);
      changed = true;
    }
  }
  if (changed) notify();
}

export function subscribeViewFind(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The view Find state of one tab, re-rendering the caller when it changes. */
export function useViewFindState(tabId: string | null): ViewFindState {
  return useSyncExternalStore(subscribeViewFind, () =>
    tabId === null ? EMPTY : viewFindOf(tabId),
  );
}

/** Forget everything. Tests only. */
export function resetViewFindForTest(): void {
  states.clear();
}
