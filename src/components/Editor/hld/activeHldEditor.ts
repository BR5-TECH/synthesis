/**
 * The HLD file of the active Editor tab, for the HLD panel
 * (`HPN-hld-panel.md` HPN-FR-WXMB, HPN-FR-MKCV, HPN-FR-ZHWE). The panel stands
 * outside the tab, so the editor gives it the headings of its buffer, the
 * selected part, and the moves of the caret.
 */
import { useSyncExternalStore } from "react";

import type { DocumentOutline } from "../useDocumentOutline";
import type { PartRange } from "./hldModel";

export interface ActiveHldEditor {
  path: string;
  /** The headings of the buffer, as the table of contents reads them. */
  headings: DocumentOutline;
  /** Where each part of the file stands on the editing surface. */
  ranges: () => PartRange[];
  /** The name of the selected part. */
  selected: string | null;
  select: (part: string | null) => void;
  /** Go to a part of the file and select it. */
  reveal: (part: string) => void;
}

let active: ActiveHldEditor | null = null;
const listeners = new Set<() => void>();

function publish(next: ActiveHldEditor | null): void {
  active = next;
  for (const listener of listeners) listener();
}

/** Show an editor to the panel. The answer takes it back, unless another editor came after it. */
export function publishHldEditor(editor: ActiveHldEditor): () => void {
  publish(editor);
  return () => {
    if (active === editor) publish(null);
  };
}

export function useActiveHldEditor(): ActiveHldEditor | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => active,
  );
}

/** Forget the editor. Tests only. */
export const resetActiveHldEditorForTest = (): void => publish(null);
