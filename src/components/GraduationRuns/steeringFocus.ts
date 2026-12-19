/**
 * Where focus goes when a permission card or a pending row of the run steering
 * part goes away (`../../../specifications/ui/RSG-run-steering.md`,
 * non-functional requirements): to the first enabled button of the next item,
 * else of an item before it, else to the composer field, else to the part
 * itself. Focus does not drop to the document body.
 */

/** The attribute that holds the request id of a permission card. */
export const PERMISSION_ITEM = "data-permission-id";
/** The attribute that holds the steering id of a pending row. */
export const PENDING_ITEM = "data-steering-id";

const COMPOSER_FIELD = '[data-testid="graduation-steer-field"]';

function firstButton(item: Element): HTMLElement | null {
  return item.querySelector<HTMLElement>("button:not(:disabled)");
}

/**
 * Move focus away from the item `id` of the kind `attribute` in `root`. The
 * item can still be in the document (its answer is accepted and the reload is
 * not done) or already gone. Focus that the author moved to another control
 * stays there.
 */
export function focusAfterLeaving(root: HTMLElement | null, attribute: string, id: string): void {
  if (!root) return;
  const items = Array.from(root.querySelectorAll(`[${attribute}]`));
  const at = items.findIndex((item) => item.getAttribute(attribute) === id);
  const active = document.activeElement;
  const inLeaving = at >= 0 && items[at].contains(active);
  if (!focusIsDropped() && !inLeaving && active !== root) return;
  const others =
    at < 0 ? items : [...items.slice(at + 1), ...items.slice(0, at).reverse()];
  for (const item of others) {
    const button = firstButton(item);
    if (button) {
      button.focus();
      return;
    }
  }
  const field = root.querySelector<HTMLElement>(COMPOSER_FIELD);
  if (field) {
    field.focus();
    return;
  }
  root.focus();
}

/** Whether focus is on nothing: the body, or no element at all. */
export function focusIsDropped(): boolean {
  const active = document.activeElement;
  return active === null || active === document.body;
}
