/**
 * What the HLD panel shows (`HPN-hld-panel.md` HPN-FR-QWJE, HPN-FR-DTEC): the
 * view, the filter text, and the document rows that the author or an open tab
 * changed.
 *
 * It is a store of the window and not a state of the panel, because a switch to
 * another panel and a hidden panel both unmount the panel, and because the
 * project line sets the view from outside (HPN-FR-VMLU). It is not saved.
 */
import { useSyncExternalStore } from "react";

/** HPN-FR-ESMW: the two views of the panel. */
export type HldPanelView = "outline" | "gaps";

export interface HldPanelState {
  view: HldPanelView;
  text: string;
  /** Whether the row of a document is expanded, by path. A path that is not here is collapsed. */
  expanded: ReadonlyMap<string, boolean>;
}

const INITIAL: HldPanelState = { view: "outline", text: "", expanded: new Map() };

let state = INITIAL;
const listeners = new Set<() => void>();

function set(next: Partial<HldPanelState>): void {
  state = { ...state, ...next };
  for (const listener of listeners) listener();
}

export const setHldPanelView = (view: HldPanelView): void => set({ view });
export const setHldPanelText = (text: string): void => set({ text });

/** HPN-FR-UTAO, HPN-FR-DTEC: expand or collapse the row of a document. */
export function setHldDocumentExpanded(path: string, expanded: boolean): void {
  if ((state.expanded.get(path) ?? false) === expanded) return;
  set({ expanded: new Map(state.expanded).set(path, expanded) });
}

/** The document of the active Editor tab that the panel saw last. */
let activeDocument: string | null = null;

/**
 * HPN-FR-DTEC: the document of the active Editor tab, or null. Its row expands
 * when it becomes that document, and not each time the panel shows again.
 */
export function noteActiveHldDocument(path: string | null): void {
  if (path === activeDocument) return;
  activeDocument = path;
  if (path !== null) setHldDocumentExpanded(path, true);
}

/** HPN-FR-VMLU: the Gaps view with an empty filter. */
export const showGapsInHldPanel = (): void => set({ view: "gaps", text: "" });

/** HPN-FR-QWJE: another project or worktree starts from the first state. */
export function resetHldPanel(): void {
  activeDocument = null;
  set(INITIAL);
}

export function useHldPanelState(): HldPanelState {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => state,
  );
}
