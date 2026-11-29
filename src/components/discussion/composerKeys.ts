/**
 * CVP-FR-40 / CMT-FR-70: the keyboard rule every composer posts with.
 *
 * **Ctrl+Enter** on Windows and Linux and **Cmd+Enter** on macOS post the
 * composer. Both modifiers are read on every platform, because a keyboard
 * attached to another platform's machine still has the key it has.
 *
 * Pure so the rule is testable without a DOM. The mention picker is not part of
 * it: while the picker is open the composer's text area never offers this key
 * to its owner, so Enter completes a nickname where the picker is open and this
 * rule posts where it is not (AGT-FR-27).
 */

import { isImeComposing, type ComposingKeyEvent } from "../../imeComposition";

export { isImeComposing };

/** The parts of a keyboard event the rule reads. */
export interface PostKeyEvent extends ComposingKeyEvent {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
}

/** Whether this key press is the post accelerator, before any state is checked. */
export function isPostAccelerator(event: PostKeyEvent): boolean {
  if (event.key !== "Enter") return false;
  if (!(event.metaKey || event.ctrlKey)) return false;
  return !isImeComposing(event);
}

