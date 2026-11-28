/**
 * The modal dialogs that are open in the window, and which one of them is on
 * top.
 *
 * Two modal dialogs can be open at the same time: for example the
 * confirmation of a write to a main branch (MBW-FR-GYVD) and the
 * external-change modal of an editor tab (EXC-FR-TYKX), which an event opens
 * without the author. The dialog that the author sees on top has the keyboard.
 * A dialog under it does not take focus and does not handle Tab or Escape
 * until it is the top dialog.
 */

/** One open modal dialog. */
export interface OpenModal {
  /** The dialog element, or null while it is not in the document. */
  root: () => HTMLElement | null;
  /** True after the dialog took its first focus. */
  started: boolean;
  /** Gives the dialog its first focus. Called once, when it is the top dialog. */
  start: () => void;
}

/** The open dialogs, in the order they opened. */
const openModals: OpenModal[] = [];

/**
 * The z-index of the outermost positioned ancestor of `el` that has one, or 0.
 * That ancestor (the scrim of a dialog) is what puts the dialog above or under
 * another one.
 */
function stackLevel(el: HTMLElement): number {
  let level = 0;
  for (let node: HTMLElement | null = el; node; node = node.parentElement) {
    const z = Number.parseInt(getComputedStyle(node).zIndex, 10);
    if (!Number.isNaN(z)) level = z;
  }
  return level;
}

/**
 * True when `a` shows above `b`. A dialog inside another dialog is above it.
 * Of two dialogs with the same z-index, the one later in the document is
 * above, as the browser paints them.
 */
function isAbove(a: HTMLElement, b: HTMLElement): boolean {
  if (a.contains(b)) return false;
  if (b.contains(a)) return true;
  const levelA = stackLevel(a);
  const levelB = stackLevel(b);
  if (levelA !== levelB) return levelA > levelB;
  return (b.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
}

/** The open dialog on top, or undefined when no dialog is in the document. */
export function topModal(): OpenModal | undefined {
  let top: OpenModal | undefined;
  let topRoot: HTMLElement | null = null;
  for (const modal of openModals) {
    const root = modal.root();
    if (!root?.isConnected) continue;
    if (!topRoot || isAbove(root, topRoot)) {
      top = modal;
      topRoot = root;
    }
  }
  return top;
}

/** Records an open dialog. Returns true when it is the top dialog now. */
export function openModal(modal: OpenModal): boolean {
  openModals.push(modal);
  return topModal() === modal;
}

/** Removes a dialog that closed. */
export function closeModal(modal: OpenModal): void {
  const at = openModals.indexOf(modal);
  if (at !== -1) openModals.splice(at, 1);
}

/** Gives the top dialog its first focus, if it did not have it yet. */
export function startTopModal(): void {
  const next = topModal();
  if (next && !next.started) next.start();
}
