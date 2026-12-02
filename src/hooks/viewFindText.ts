/**
 * EFR-FR-NGUE: the text a read-only view shows, read from its DOM, and the way
 * back from an offset in that text to a DOM position.
 *
 * The view Find panel matches what the view renders in its current rendering,
 * so the text comes from the rendered elements rather than from a source
 * string. Text in two different blocks is joined by a line break, so a literal
 * query never matches across the end of a paragraph, a row, or a list item.
 */

/** Elements that start a new block of text. */
const BLOCK_SELECTOR = [
  "p", "div", "li", "pre", "blockquote", "section", "article", "header",
  "footer", "table", "tr", "td", "th", "ul", "ol", "dl", "dt", "dd",
  "h1", "h2", "h3", "h4", "h5", "h6", "figure", "figcaption", "summary",
  "details",
].join(",");

/**
 * Text under these is not what the view shows to a reader: hidden text, the
 * band itself, and controls (their labels are chrome, and the text of a form
 * field has no range the highlight can paint).
 */
const SKIP_SELECTOR = [
  '[aria-hidden="true"]', "[hidden]", "[data-view-find-skip]", "script", "style", "template",
  "button", "input", "textarea", "select", '[role="toolbar"]',
].join(",");

interface Segment {
  node: Text;
  /** Offset of the node's first character in the joined text. */
  start: number;
}

export interface ViewTextIndex {
  text: string;
  segments: Segment[];
}

export const EMPTY_VIEW_TEXT: ViewTextIndex = { text: "", segments: [] };

/**
 * EFR-FR-NGUE: read the shown text of `root`, in document order.
 *
 * @param skip a selector for more chrome that is not the document's text,
 *   such as the line numbers of a comparison.
 */
export function readViewText(root: HTMLElement, skip?: string): ViewTextIndex {
  const doc = root.ownerDocument;
  const selector = skip ? `${SKIP_SELECTOR},${skip}` : SKIP_SELECTOR;
  const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (node) =>
      node.parentElement?.closest(selector) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  });
  const segments: Segment[] = [];
  let text = "";
  let lastBlock: Element | null = null;
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    if (node.data === "") continue;
    const block = node.parentElement?.closest(BLOCK_SELECTOR) ?? root;
    if (segments.length > 0 && block !== lastBlock && !text.endsWith("\n")) text += "\n";
    lastBlock = block;
    segments.push({ node, start: text.length });
    text += node.data;
  }
  return { text, segments };
}

/**
 * The DOM position of `offset` in the joined text. An offset on a line break
 * that joins two blocks resolves to the start of the next block.
 */
function positionOf(index: ViewTextIndex, offset: number): { node: Text; offset: number } | null {
  const { segments } = index;
  if (segments.length === 0) return null;
  let lo = 0;
  let hi = segments.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (segments[mid].start <= offset) lo = mid;
    else hi = mid - 1;
  }
  const seg = segments[lo];
  const within = offset - seg.start;
  if (within <= seg.node.data.length) return { node: seg.node, offset: within };
  const next = segments[lo + 1];
  return next ? { node: next.node, offset: 0 } : { node: seg.node, offset: seg.node.data.length };
}

/** A DOM range over `[start, end)` of the joined text, or null when the nodes left the DOM. */
export function rangeOf(index: ViewTextIndex, start: number, end: number): Range | null {
  const from = positionOf(index, start);
  const to = positionOf(index, end);
  if (!from || !to || !from.node.isConnected || !to.node.isConnected) return null;
  const range = from.node.ownerDocument.createRange();
  try {
    range.setStart(from.node, Math.min(from.offset, from.node.data.length));
    range.setEnd(to.node, Math.min(to.offset, to.node.data.length));
  } catch {
    return null;
  }
  return range;
}

/** The nearest element that scrolls its content on the vertical axis. */
function scrollerOf(el: Element | null): HTMLElement | null {
  for (let node = el; node; node = node.parentElement) {
    const { overflowY } = node.ownerDocument.defaultView!.getComputedStyle(node);
    if (overflowY === "auto" || overflowY === "scroll") return node as HTMLElement;
  }
  return null;
}

/**
 * EFR-FR-NBQV: bring a match into view. It scrolls by the rectangle of the
 * match itself, because the element that holds it can be a whole source page
 * taller than the view. Where the layout gives no rectangle (no layout engine,
 * as in a test), the element that holds the match is brought into view.
 */
export function revealRange(range: Range): void {
  const host = range.startContainer.parentElement;
  const rect =
    typeof range.getBoundingClientRect === "function" ? range.getBoundingClientRect() : null;
  const scroller = scrollerOf(host);
  if (rect && scroller && (rect.width > 0 || rect.height > 0)) {
    const box = scroller.getBoundingClientRect();
    if (rect.top < box.top || rect.bottom > box.bottom) {
      // Centre the match, so the lines around it show too.
      scroller.scrollTop += rect.top - box.top - (box.height - rect.height) / 2;
    }
    return;
  }
  host?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
}
