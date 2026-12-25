/**
 * Whether the focus stands on nothing that `part` can use: on the page, or on a
 * box around `part`. A control that goes away leaves the focus on the page. In
 * WebKit a click on a button gives it to the nearest box that takes the focus,
 * and not to the button.
 */
export function isFocusLost(part: HTMLElement | null): boolean {
  const active = document.activeElement;
  if (!active || active === document.body || !active.isConnected) return true;
  return part !== null && active !== part && active.contains(part);
}
