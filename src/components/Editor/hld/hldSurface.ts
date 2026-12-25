/**
 * The HLD features on the two editing surfaces of the Editor tab
 * (`HLE-hld-editor.md` HLE-FR-PNUW): the feature that holds the caret, and the
 * move of the caret to a feature.
 *
 * On the rich surface a feature starts at a heading of level 3 to 6 whose text
 * starts with its ID, or at a paragraph of a list item whose text starts with
 * its ID in bold (`HLI-hld-index.md` HLI-FR-MJIS). Each of them can carry the
 * ID in a hidden marker instead (HLI-FR-PRNP). On the source surface the
 * ranges of `hldModel.ts` apply.
 */
import type { Editor as TiptapEditor } from "@tiptap/react";
import { TextSelection } from "@tiptap/pm/state";
import type { Node as PmNode } from "@tiptap/pm/model";

import { firstWord } from "../../../markdown/markers";
import { hiddenIdOfNode } from "../../markdownIdMarkers";
import { revealSource } from "../useDocumentOutline";
import { featureAt, featureRanges, titledLines } from "./hldModel";

/** The feature ID that a text block starts, or null. */
function startedFeature(node: PmNode, parent: PmNode | null, ids: ReadonlySet<string>): string | null {
  const word = firstWord(node.textContent);
  const token = ids.has(word) ? word : hiddenIdOfNode(node);
  if (token === null || !ids.has(token)) return null;
  if (node.type.name === "heading") return (node.attrs.level as number) >= 3 ? token : null;
  if (parent?.type.name !== "listItem") return null;
  const first = node.firstChild;
  return first?.marks.some((m) => m.type.name === "bold") ? token : null;
}

/** Each text block of the rich document, with its position and parent. */
function eachTextblock(doc: PmNode, visit: (node: PmNode, pos: number, parent: PmNode | null) => boolean | void) {
  let stop = false;
  doc.descendants((node, pos, parent) => {
    if (stop) return false;
    if (!node.isTextblock) return true;
    if (visit(node, pos, parent) === false) stop = true;
    return false;
  });
}

/** HLE-FR-PNUW: the feature that holds the caret of the rich surface. */
export function richFeatureAtCaret(editor: TiptapEditor, ids: ReadonlySet<string>): string | null {
  const caret = editor.state.selection.from;
  const { doc } = editor.state;
  let current: string | null = null;
  let level: number | null = null;
  let itemEnd = 0;
  eachTextblock(doc, (node, pos, parent) => {
    if (pos > caret) return false;
    // A list feature ends where the text leaves its item.
    if (current !== null && level === null && pos >= itemEnd) current = null;
    const started = startedFeature(node, parent, ids);
    if (started) {
      current = started;
      level = node.type.name === "heading" ? (node.attrs.level as number) : null;
      if (level === null) itemEnd = doc.resolve(pos).after();
      return;
    }
    if (node.type.name === "heading") {
      const at = node.attrs.level as number;
      if (current !== null && level !== null && at <= level) current = null;
    }
  });
  return current;
}

/** HLE-FR-PNUW: the feature that holds the caret of the source surface. */
export function sourceFeatureAtCaret(el: HTMLTextAreaElement, ids: ReadonlySet<string>): string | null {
  return featureAt(featureRanges(el.value, ids), el.selectionStart);
}

/**
 * HLE-FR-PNUW: put the caret at the start of a feature and scroll it into view.
 * False where the surface has no such feature.
 */
export function revealFeature(
  editor: TiptapEditor | null,
  source: HTMLTextAreaElement | null,
  mode: "wysiwyg" | "text",
  featureId: string,
): boolean {
  if (mode === "text") {
    if (!source) return false;
    const range = featureRanges(source.value, new Set([featureId]))[0];
    return range ? revealSource(source, range.start) : false;
  }
  if (!editor) return false;
  const ids = new Set([featureId]);
  let found = -1;
  eachTextblock(editor.state.doc, (node, pos, parent) => {
    if (startedFeature(node, parent, ids)) {
      found = pos;
      return false;
    }
  });
  if (found < 0) return false;
  const { view } = editor;
  view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, found + 1)));
  view.focus();
  const dom = view.nodeDOM(found);
  if (dom instanceof HTMLElement && typeof dom.scrollIntoView === "function") {
    dom.scrollIntoView({ behavior: "smooth", block: "start" });
  }
  return true;
}

/**
 * HLE-FR-KWVJ: a finder of the titled block over the caret in the source of the
 * file. The rich surface has no offsets of the file, so the block is found by
 * its title and its order among the blocks with the same title. The finder
 * answers null where no titled block is over the caret.
 */
export function titledBlockFinder(editor: TiptapEditor): (source: string) => number | null {
  const { doc, selection } = editor.state;
  const titles = (text: string) => text.replace(/[*_`\\]/g, "").trim().replace(/\.$/, "").trimEnd();
  const { $from } = selection;
  let itemStart = -1;
  for (let depth = $from.depth; depth > 0 && itemStart < 0; depth -= 1) {
    const node = $from.node(depth);
    if (node.type.name === "listItem" && node.firstChild && boldStart(node.firstChild)) itemStart = $from.before(depth);
  }
  let headingStart = -1;
  const seen: { pos: number; title: string }[] = [];
  eachTextblock(doc, (node, pos, parent) => {
    if (pos > selection.from) return false;
    if (node.type.name === "heading" && (node.attrs.level as number) >= 3) {
      headingStart = pos;
      seen.push({ pos, title: titles(node.textContent) });
    } else if (node.type.name === "heading") {
      headingStart = -1;
    } else if (parent?.type.name === "listItem" && parent.firstChild === node) {
      const bold = boldStart(node);
      if (bold) seen.push({ pos: pos - 1, title: titles(bold) });
    }
  });
  const at = seen.findIndex((s) => s.pos === (itemStart >= 0 ? itemStart : headingStart));
  if (at < 0) return () => null;
  const title = seen[at].title;
  const nth = seen.slice(0, at).filter((s) => s.title === title).length;
  return (source) => titledLines(source).filter((t) => titles(t.title) === title)[nth]?.start ?? null;
}

/** The bold text that starts a text block, or null. */
function boldStart(node: PmNode): string | null {
  let text = "";
  for (let i = 0; i < node.childCount && node.child(i).marks.some((m) => m.type.name === "bold"); i += 1) {
    text += node.child(i).textContent;
  }
  return text.trim() === "" ? null : text;
}
