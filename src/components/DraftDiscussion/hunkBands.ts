/**
 * DCR-FR-LVXV: the blocks of the document that a removal touches.
 *
 * A removal is drawn twice: its own words are struck through where they stand,
 * and each block that holds some of them is drawn as one band from edge to
 * edge of the page (DCR-FR-FEEY). The band covers the whole block, also where
 * the hunk removes only some of its words, so the author sees the old block
 * and the new block as two blocks.
 */
import type { Node as PMNode } from "@tiptap/pm/model";
import { Decoration } from "@tiptap/pm/view";

import { diagramKindOf } from "../diagramKind";

/** The class that a band adds to a block of the document. */
export const BAND_CLASS = "hunk-band";

/** One block that a removal touches, by its position in the document. */
export interface BandBlock {
  from: number;
  to: number;
  /** The removal takes every word of the block. */
  whole: boolean;
}

/** The lists and quotes that hold a block, which move its text in from the page edge. */
export interface BlockIndent {
  lists: number;
  quotes: number;
}

const LIST_TYPES = new Set(["bulletList", "orderedList"]);

/**
 * DCR-FR-FEEY: the lists and quotes around the position `pos`. A band in a list
 * item goes out past the indent of each list, so it reaches the page edge.
 */
export function indentAt(doc: PMNode, pos: number): BlockIndent {
  const $pos = doc.resolve(Math.min(Math.max(pos, 0), doc.content.size));
  const indent: BlockIndent = { lists: 0, quotes: 0 };
  for (let depth = $pos.depth; depth > 0; depth -= 1) {
    const name = $pos.node(depth).type.name;
    if (LIST_TYPES.has(name)) indent.lists += 1;
    else if (name === "blockquote") indent.quotes += 1;
  }
  return indent;
}

/** The style that gives a band, a foot, or a proposed block its indent. */
export function indentStyle(indent: BlockIndent): string {
  return `--hunk-lists: ${indent.lists}; --hunk-quotes: ${indent.quotes};`;
}

/**
 * The textblocks that hold some of `from`..`to`.
 *
 * A block that the range only meets at its edge holds none of the removed
 * text and gets no band: a removal that starts at the end of one paragraph
 * removes nothing of that paragraph. An empty block inside the range is
 * removed whole, so it gets a band. A diagram fence gets none, because a
 * diagram hunk draws it (DCR-FR-JKVA).
 */
export function bandBlocks(doc: PMNode, from: number, to: number): BandBlock[] {
  const out: BandBlock[] = [];
  if (to <= from) return out;
  doc.nodesBetween(from, to, (node, pos) => {
    if (!node.isTextblock) return true;
    const start = pos + 1;
    const end = pos + node.nodeSize - 1;
    const overlap = Math.min(to, end) - Math.max(from, start);
    const emptyInside = node.content.size === 0 && from <= start && end <= to;
    if ((overlap > 0 || emptyInside) && diagramKindOf(node) === null) {
      out.push({ from: pos, to: pos + node.nodeSize, whole: from <= start && end <= to });
    }
    return false;
  });
  return out;
}

/**
 * DCR-FR-07 / DCR-FR-LVXV: the band decorations of one removal.
 *
 * Each band but the last, and the last too when the foot of a deletion follows
 * it (`footFollows`), is joined: it paints the gap down to the next band, so the
 * bands of one removal read as one band. The gap is painted and not removed, so
 * no text of the document moves.
 */
export function bandDecorations(
  doc: PMNode,
  from: number,
  to: number,
  stateClasses: string[],
  focused: boolean,
  footFollows = false,
): Decoration[] {
  const blocks = bandBlocks(doc, from, to);
  return blocks.map((block, index) =>
    Decoration.node(block.from, block.to, {
      // A block that goes whole needs no tint on its words: the band already
      // says that all of it goes. A partial removal tints the words that go.
      class: [
        BAND_CLASS,
        block.whole ? `${BAND_CLASS}--whole` : "",
        index < blocks.length - 1 || footFollows ? `${BAND_CLASS}--joined` : "",
        ...stateClasses,
      ]
        .filter(Boolean)
        .join(" "),
      style: indentStyle(indentAt(doc, block.from + 1)),
      // Not `data-hunk` and not `data-focused`: the chip, the gutter map, and
      // the scroll find a change by those, and a band is not a change of its own.
      "data-band-focused": String(focused),
    }),
  );
}
