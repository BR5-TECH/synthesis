/**
 * Brings an entry of the run timeline into view
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-PEZC, RTL-FR-NVFD,
 * RTL-FR-LILR).
 *
 * It moves the scroller of the region alone. `scrollIntoView` moves each
 * ancestor that holds more than it shows, one that hides its overflow included,
 * and the panel around the region then stands shifted with no scrollbar to bring
 * it back.
 */

/** The nearest ancestor that scrolls, or null. */
function scrollerOf(node: Element): Element | null {
  for (let at = node.parentElement; at; at = at.parentElement) {
    const { overflowY } = getComputedStyle(at);
    if (overflowY === "auto" || overflowY === "scroll") return at;
  }
  return null;
}

const px = (value: string) => Number.parseFloat(value) || 0;

/**
 * Scrolls `node` into view. A header whose part is open goes to the top, because
 * the part stands under it, unless it stands in the upper half already. A header
 * that is all there is to see moves by the least that shows it.
 *
 * The hosts keep their foot bar clear with `scroll-padding-bottom`.
 */
export function bringIntoView(node: Element, headerAlone: boolean): void {
  const scroller = scrollerOf(node);
  if (!scroller) return;
  const top = scroller.getBoundingClientRect().top + scroller.clientTop;
  const height = scroller.clientHeight;
  const at = node.getBoundingClientRect();
  if (headerAlone) {
    const bottom = top + height - px(getComputedStyle(scroller).scrollPaddingBottom);
    if (at.top < top) scroller.scrollTop += at.top - top;
    else if (at.bottom > bottom) scroller.scrollTop += at.bottom - bottom;
    return;
  }
  if (at.top >= top && at.bottom <= top + height / 2) return;
  scroller.scrollTop += at.top - top - px(getComputedStyle(node).scrollMarginTop);
}
