/**
 * The HLD features on the two editing surfaces of the Editor tab
 * (`HLE-hld-editor.md` HLE-FR-PNUW): the feature that holds the caret, and the
 * move of the caret to a feature.
 *
 * On the rich surface a feature starts at a heading of level 3 to 6 whose text
 * starts with its ID, or at a paragraph of a list item whose text starts with
 * its ID in bold (`HLI-hld-index.md` HLI-FR-MJIS). On the source surface the
 * ranges of `hldModel.ts` apply.
 */
import type { Editor as TiptapEditor } from "@tiptap/react";
import { TextSelection } from "@tiptap/pm/state";
import type { Node as PmNode } from "@tiptap/pm/model";

import { revealSource } from "../useDocumentOutline";
import { featureAt, featureRanges } from "./hldModel";

const firstToken = (text: string) => text.trimStart().split(/\s+/, 1)[0] ?? "";

/** The feature ID that a text block starts, or null. */
function startedFeature(node: PmNode, parent: PmNode | null, ids: ReadonlySet<string>): string | null {
  const token = firstToken(node.textContent);
  if (!ids.has(token)) return null;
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
  let current: string | null = null;
  let level: number | null = null;
  eachTextblock(editor.state.doc, (node, pos, parent) => {
    if (pos > caret) return false;
    const started = startedFeature(node, parent, ids);
    if (started) {
      current = started;
      level = node.type.name === "heading" ? (node.attrs.level as number) : null;
      return;
    }
    if (node.type.name === "heading") {
      const at = node.attrs.level as number;
      if (current !== null && (level === null || at <= level)) current = null;
    } else if (level === null && parent?.type.name === "doc") {
      // A list feature ends where the text leaves the list.
      current = null;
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
