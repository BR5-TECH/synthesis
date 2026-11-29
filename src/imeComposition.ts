/**
 * SNV-FR-PZJJ: whether a key press belongs to an IME composition.
 *
 * While the author composes text with an input method (Japanese, Chinese),
 * Enter and Escape confirm or drop the composition. No field, dialog, overlay,
 * or menu of the application acts on that key press.
 *
 * `isComposing` is what a key press inside a composition carries. WebKit
 * reports the key that ends a composition with `keyCode` 229 and no flag, so
 * both are read. The function takes a DOM `KeyboardEvent` and a React keyboard
 * event alike: a React event carries the flag on its `nativeEvent`.
 */

/** The parts of a keyboard event the rule reads. */
export interface ComposingKeyEvent {
  isComposing?: boolean;
  keyCode?: number;
  nativeEvent?: { isComposing?: boolean; keyCode?: number };
}

/** The key code browsers report for any key pressed during an IME composition. */
const IME_KEY_CODE = 229;

export function isImeComposing(event: ComposingKeyEvent): boolean {
  return (
    event.isComposing === true ||
    event.nativeEvent?.isComposing === true ||
    event.keyCode === IME_KEY_CODE ||
    event.nativeEvent?.keyCode === IME_KEY_CODE
  );
}
