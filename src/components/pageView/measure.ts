/**
 * Reads the layout of the rich surface for the page view: each block that a
 * page can end before or inside, in the plain flow (see `paginate.ts`).
 *
 * The caller hides the page breaks first, so what is read here is the plain
 * flow. Every read then uses one layout of the document.
 */
import type { Node as PMNode, ResolvedPos } from "@tiptap/pm/model";
import type { EditorView } from "@tiptap/pm/view";

import { isDiagramFence } from "../markdownMermaid";
import { headingBefore, lineSpace } from "./geometry";
import type { BlockKind, FlowBlock } from "./paginate";

/** A block of the flow, and where the document breaks for it. */
export interface MeasuredBlock extends FlowBlock {
  /** The document position of a break before the whole block. */
  before: number;
  /** The document position where `line` of the block starts. */
  lineStart: (line: number) => number;
  /**
   * The left edge of a break at `line`, from the left edge of the page. A break
   * in a list or a quote is indented, but it covers the whole page.
   */
  left: (line: number) => number;
  /** The space above the text that the block has in its own box. */
  lead: number;
  /** The columns of the table where the break stands between two rows, or 0. */
  columns: number;
}

/**
 * The position before the block, outside every list item, list, quote, and
 * table that the block starts. So a marker or a bar moves with its block.
 */
function outermostStart($pos: ResolvedPos): number {
  let pos = $pos.pos;
  for (let depth = $pos.depth; depth > 0 && $pos.index(depth) === 0; depth -= 1) {
    pos = $pos.before(depth);
  }
  return pos;
}

/** The left edge of the content of `element`, from the left edge of the page. */
function contentLeft(element: HTMLElement, sheetLeft: number): number {
  const style = getComputedStyle(element);
  const inset = (parseFloat(style.borderLeftWidth) || 0) + (parseFloat(style.paddingLeft) || 0);
  return element.getBoundingClientRect().left + inset - sheetLeft;
}

/** The bottom edge of each text line of `dom`, where the last one is `bottom`. */
function lineBottomsOf(dom: HTMLElement, origin: number, bottom: number): number[] {
  const range = dom.ownerDocument.createRange();
  range.selectNodeContents(dom);
  const lines: Array<{ top: number; bottom: number }> = [];
  for (const rect of Array.from(range.getClientRects())) {
    if (rect.height <= 0) continue;
    const last = lines[lines.length - 1];
    const middle = (rect.top + rect.bottom) / 2;
    if (last && middle > last.top && middle < last.bottom) {
      last.top = Math.min(last.top, rect.top);
      last.bottom = Math.max(last.bottom, rect.bottom);
    } else if (!last || rect.top >= last.bottom - 1 || middle >= last.bottom) {
      lines.push({ top: rect.top, bottom: rect.bottom });
    }
  }
  const edges = lines
    .slice(0, -1)
    .map((line, index) => (line.bottom + lines[index + 1].top) / 2 - origin);
  edges.push(bottom);
  return edges;
}

/** The first position of the textblock at `pos` whose text is below `edge`. */
function positionBelow(view: EditorView, pos: number, node: PMNode, edge: number): number {
  let low = pos + 1;
  let high = pos + 1 + node.content.size;
  while (low < high) {
    const middle = (low + high) >> 1;
    const at = view.coordsAtPos(middle, 1);
    if ((at.top + at.bottom) / 2 > edge) high = middle;
    else low = middle + 1;
  }
  return low;
}

function kindOf(node: PMNode): BlockKind {
  if (node.type.name === "verticalBreak") return node.attrs.level === 1 ? "pageBreak" : "space";
  if (!node.isTextblock || node.content.size === 0) return "solid";
  return node.type.spec.code ? "code" : "text";
}

/** The space that the box of a code block keeps below its last line on a page. */
function codeInset(dom: HTMLElement): number {
  return parseFloat(getComputedStyle(dom).paddingBottom) || 0;
}

/** Each block of the document, in order. */
export function measureBlocks(view: EditorView, scale: number): MeasuredBlock[] {
  const sheet = view.dom.getBoundingClientRect();
  const style = getComputedStyle(view.dom);
  const origin = sheet.top + (parseFloat(style.paddingTop) || 0);
  const blocks: MeasuredBlock[] = [];

  const add = (node: PMNode, pos: number, kind: BlockKind) => {
    const dom = view.nodeDOM(pos);
    if (!(dom instanceof HTMLElement)) return;
    const box = dom.getBoundingClientRect();
    const isHeading = node.type.name === "heading";
    const level = isHeading ? Number(node.attrs.level) : 0;
    const before = isHeading ? headingBefore(level, scale) : 0;
    const bottom = box.bottom - origin;
    let bottoms: number[] | null = null;
    const lineBottoms = () => (bottoms ??= lineBottomsOf(dom, origin, bottom));
    const $pos = view.state.doc.resolve(pos);
    const start = outermostStart($pos);
    blocks.push({
      kind,
      top: box.top - origin + before,
      bottom,
      hang: kind === "text" ? lineSpace(level, scale) : kind === "code" ? -codeInset(dom) : 0,
      keepNext: isHeading,
      lineBottoms: kind === "text" || kind === "code" ? lineBottoms : undefined,
      // A heading moves up into the space after the block before it.
      lead: isHeading ? before + (parseFloat(getComputedStyle(dom).marginTop) || 0) : 0,
      before: start,
      lineStart: (line) => positionBelow(view, pos, node, lineBottoms()[line - 1] + origin),
      left: (line) => {
        const holder = line > 0 ? dom : view.domAtPos(start).node;
        return holder instanceof HTMLElement ? contentLeft(holder, sheet.left) : 0;
      },
      columns: view.state.doc.resolve(start).parent.type.name === "table" ? node.childCount : 0,
    });
  };

  view.state.doc.descendants((node, pos) => {
    // PGV-FR-LGZW: a row moves as a whole, so nothing in it is a block.
    if (node.type.name === "tableRow" || isDiagramShown(view, node, pos)) {
      add(node, pos, "solid");
      return false;
    }
    if (node.isTextblock || node.isAtom) {
      add(node, pos, kindOf(node));
      return false;
    }
    return true;
  });
  return blocks;
}

/** PGV-FR-EOJN: a fence that shows its diagram has no lines. */
function isDiagramShown(view: EditorView, node: PMNode, pos: number): boolean {
  if (!isDiagramFence(node)) return false;
  const dom = view.nodeDOM(pos);
  if (!(dom instanceof HTMLElement)) return false;
  const shown = dom.getAttribute("data-diagram-view");
  return shown === "diagram" || shown === "pending";
}
