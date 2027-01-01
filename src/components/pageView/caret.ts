/**
 * PGV-FR-YKUE: the caret at a page break: Up and Down across a break in a code
 * block, and a click between two pages.
 *
 * Both browser engines move the caret over a break in a paragraph by
 * themselves. In preformatted text they do not: one goes to the start of the
 * block and the other stays. So the page view finds the position itself.
 */
import type { Node as PMNode, ResolvedPos } from "@tiptap/pm/model";
import { Selection, TextSelection } from "@tiptap/pm/state";
import type { EditorView } from "@tiptap/pm/view";

import { isDiagramFence } from "../markdownMermaid";

/** Two positions are on one line when their middles are this near, in pixels. */
const SAME_LINE = 3;

/** The position nearest to `left` on the line of `start`, in direction `step`. */
function nearestOnLine(
  view: EditorView,
  start: number,
  end: number,
  step: 1 | -1,
  left: number,
): number {
  const line = view.coordsAtPos(start, 1).top;
  let best = start;
  let distance = Infinity;
  for (let pos = start; step === 1 ? pos <= end : pos >= end; pos += step) {
    const at = view.coordsAtPos(pos, 1);
    if (Math.abs(at.top - line) > SAME_LINE) break;
    if (Math.abs(at.left - left) < distance) {
      distance = Math.abs(at.left - left);
      best = pos;
    }
  }
  return best;
}

/** Moves the caret over a break, and says whether it did. */
export function moveOverBreak(
  view: EditorView,
  event: KeyboardEvent,
  breaks: readonly number[],
): boolean {
  const up = event.key === "ArrowUp";
  if (!up && event.key !== "ArrowDown") return false;
  if (event.altKey || event.metaKey || event.ctrlKey || view.composing) return false;
  const { selection, doc } = view.state;
  if (!(selection instanceof TextSelection)) return false;
  const { $head, $anchor } = selection;
  if (!$head.parent.type.spec.code) return false;
  const from = $head.start();
  const to = $head.end();
  const head = $head.pos;
  const at = view.coordsAtPos(head, 1);
  for (const gap of breaks) {
    if (gap <= from || gap > to) continue;
    const edge = view.coordsAtPos(up ? gap : gap - 1, up ? 1 : -1);
    const beside = up ? head >= gap : head < gap;
    if (!beside || Math.abs(edge.top - at.top) > SAME_LINE) continue;
    const pos = up
      ? nearestOnLine(view, gap - 1, from, -1, at.left)
      : nearestOnLine(view, gap, to, 1, at.left);
    const anchor = event.shiftKey ? $anchor.pos : pos;
    view.dispatch(
      view.state.tr.setSelection(TextSelection.create(doc, anchor, pos)).scrollIntoView(),
    );
    return true;
  }
  return false;
}

/**
 * The text position nearest to the break at `gap`, above or below it. A node
 * that holds no text is passed, because the next key would replace it, and so
 * is a diagram, because its source can be hidden.
 */
function textBesideBreak(doc: PMNode, gap: number, above: boolean): ResolvedPos | null {
  const dir = above ? -1 : 1;
  const $gap = doc.resolve(gap);
  if ($gap.parent.isTextblock) return doc.resolve(above ? gap - 1 : gap);
  let found = Selection.findFrom($gap, dir, true);
  while (found && isDiagramFence(found.$head.parent)) {
    const { $head } = found;
    found = Selection.findFrom(doc.resolve(above ? $head.before() : $head.after()), dir, true);
  }
  return found?.$head ?? null;
}

/**
 * A click between two pages puts the caret on the nearest line of text: of the
 * page above the band of field, or of the page below it.
 */
export function selectBesideBreak(
  view: EditorView,
  gap: number,
  above: boolean,
  left: number,
  extend: boolean,
): void {
  const { doc, selection } = view.state;
  const $text = textBesideBreak(doc, gap, above);
  if ($text) {
    const pos = above
      ? nearestOnLine(view, $text.pos, $text.start(), -1, left)
      : nearestOnLine(view, $text.pos, $text.end(), 1, left);
    const anchor = extend ? selection.anchor : pos;
    view.dispatch(view.state.tr.setSelection(TextSelection.create(doc, anchor, pos)));
  }
  view.focus();
}
