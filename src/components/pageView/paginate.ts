/**
 * Where the pages of a document end (`PGV-page-view.md` PGV-FR-HVRC to
 * PGV-FR-XDIF). Pure arithmetic on measured heights: no DOM and no document.
 *
 * A block is measured in the **plain flow**, which is the document with no page
 * breaks. Its `top` and `bottom` leave out the space around it, because a page
 * break removes that space.
 */

/** What a block is, for the break rules. */
export type BlockKind =
  /** A paragraph or a heading: breaks between lines, two lines on each side. */
  | "text"
  /** A code block: breaks between any two lines. */
  | "code"
  /** A row, a picture, a diagram: moves as a whole. */
  | "solid"
  /** A V2, V3, or V4 break: empty space, which is no content (DXP-FR-RWWA). */
  | "space"
  /** A V1 break: ends its page. */
  | "pageBreak";

export interface FlowBlock {
  kind: BlockKind;
  top: number;
  bottom: number;
  /**
   * The space between lines that can hang below the last line of a page. It is
   * negative for a block that keeps space below each last line.
   */
  hang?: number;
  /** PGV-FR-SAQK: the block stays on the page of the start of the next one. */
  keepNext?: boolean;
  /**
   * The bottom edge of each line, in order; the last one is `bottom`. Called
   * only for a block that crosses the end of a page, because it is slow.
   */
  lineBottoms?: () => readonly number[];
}

export interface PageBreak {
  /** The block that starts the page, or that continues on it. */
  block: number;
  /** The line of the block that starts the page. 0 is the whole block. */
  line: number;
  /** The plain-flow position that moves to the top of the page. */
  at: number;
  /** The page that starts here, from 0. */
  page: number;
}

export interface Pagination {
  breaks: PageBreak[];
  pages: number;
}

export interface PageSize {
  /** The height of the text area of a page. */
  text: number;
  /** The distance from the top of a page to the top of the next page. */
  pitch: number;
}

/** A rounding of the layout engine never moves a line to the next page. */
const TOLERANCE = 0.5;

/** The height that must fit, from the top of the flow to `bottom`. */
const inkBottom = (block: FlowBlock, bottom = block.bottom) => bottom - (block.hang ?? 0);

const isContent = (block: FlowBlock) => block.kind !== "space" && block.kind !== "pageBreak";

/** The least lines of a block on each side of a break (PGV-FR-UPXM). */
const leastLines = (block: FlowBlock) => (block.kind === "text" ? 2 : 1);

/**
 * The line that starts the next page when `block` crosses `limit`, or 0 when
 * the block cannot break there. `from` is the first line on this page.
 */
function breakLine(block: FlowBlock, lines: readonly number[], from: number, limit: number): number {
  const least = leastLines(block);
  let fit = from;
  while (fit < lines.length && inkBottom(block, lines[fit]) <= limit + TOLERANCE) fit += 1;
  const line = Math.min(fit, lines.length - least);
  return line - from >= least ? line : 0;
}

/** The pages of `blocks`. The first page starts at position 0 of the flow. */
export function paginate(blocks: readonly FlowBlock[], size: PageSize): Pagination {
  const breaks: PageBreak[] = [];
  const firstContent = blocks.findIndex(isContent);
  const lastContent = blocks.reduce((last, block, index) => (isContent(block) ? index : last), -1);
  let page = 0;
  /** The plain-flow position at the top of the page. */
  let start = 0;
  /** The block that starts the page, or that continues on it. */
  let first = 0;
  /** The lowest text of the last block that is not a V1 break. */
  let reach = 0;
  /** A V1 break ended the page, and the next block starts a new one. */
  let ended = false;

  const open = (block: number, line: number, at: number, skip = 1) => {
    page += skip;
    start = at;
    first = block;
    breaks.push({ block, line, at, page });
  };
  /** PGV-FR-CTYB: the pages that the content up to `bottom` takes from `start`. */
  const taken = (bottom: number) =>
    1 + Math.max(0, Math.ceil((bottom - start - size.text - TOLERANCE) / size.pitch));

  for (let index = 0; index < blocks.length; index += 1) {
    const block = blocks[index];
    if (ended) {
      ended = false;
      open(index, 0, block.top, taken(reach));
    }
    if (block.kind === "pageBreak") {
      // PGV-FR-XDIF: no break at the start or at the end of the document.
      ended = firstContent !== -1 && firstContent < index && lastContent > index;
      continue;
    }
    const ink = inkBottom(block);
    const before = reach;
    reach = ink;
    if (ink <= start + size.text + TOLERANCE) continue;

    const lines: readonly number[] = block.lineBottoms?.() ?? [];
    let from = 0;
    let line = breakLine(block, lines, from, start + size.text);
    if (line === 0 && index > first) {
      // The block moves as a whole, with the headings directly before it.
      let lead = index;
      while (lead > first && blocks[lead - 1].keepNext) lead -= 1;
      // A page of headings alone stays as it is: to move it gains nothing.
      if (lead === first) lead = index;
      // PGV-FR-CTYB: a block before this one can already run past the page.
      open(lead, 0, blocks[lead].top, taken(lead === index ? before : inkBottom(blocks[lead - 1])));
      // The blocks that moved are looked at again from the new page.
      index = lead - 1;
      continue;
    }
    while (ink > start + size.text + TOLERANCE) {
      if (line === 0) {
        // The block starts the page and is too tall for the line rule. It
        // breaks where it must, or it has no line that fits and runs on.
        line = from;
        const limit = start + size.text + TOLERANCE;
        while (line < lines.length - 1 && inkBottom(block, lines[line]) <= limit) line += 1;
        if (line === from) break;
      }
      open(index, line, lines[line - 1]);
      from = line;
      line = breakLine(block, lines, from, start + size.text);
    }
  }
  return { breaks, pages: page + taken(reach) };
}
