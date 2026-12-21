/**
 * Brings an entry of the run timeline into view
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-PEZC, RTL-FR-NVFD,
 * RTL-FR-LILR).
 */

/** The nearest ancestor that scrolls, or null. */
function scrollerOf(node: Element): Element | null {
  for (let at = node.parentElement; at; at = at.parentElement) {
    const { overflowY } = getComputedStyle(at);
    if (overflowY === "auto" || overflowY === "scroll") return at;
  }
  return null;
}

/**
 * Scrolls `node` into view. A header whose part is open goes to the top, because
 * the part stands under it, unless it stands in the upper half already. A header
 * that is all there is to see moves by the least that shows it.
 *
 * The hosts keep their foot bar clear with `scroll-padding-bottom`.
 */
export function bringIntoView(node: Element, headerAlone: boolean): void {
  if (!headerAlone) {
    const scroller = scrollerOf(node);
    const view = scroller?.getBoundingClientRect();
    const at = node.getBoundingClientRect();
    const upperHalf = view && at.top >= view.top && at.bottom <= view.top + view.height / 2;
    if (upperHalf) return;
  }
  node.scrollIntoView?.({ block: headerAlone ? "nearest" : "start", inline: "nearest" });
}
