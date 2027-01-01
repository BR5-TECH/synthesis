/**
 * The HLD parts on the two editing surfaces of the Editor tab
 * (`HLE-hld-editor.md` HLE-FR-PNUW, `HPN-hld-panel.md` HPN-FR-HCWD): where each part stands, and
 * the move of the caret to a part.
 *
 * On the rich surface the offsets are positions of the document. On the source
 * surface they are offsets of the text. A hidden ID stands in a marker of the
 * block (`HLI-hld-index.md` HLI-FR-UXHN).
 */
import type { Editor as TiptapEditor } from "@tiptap/react";
import { TextSelection } from "@tiptap/pm/state";
import type { Node as PmNode } from "@tiptap/pm/model";

import { endScrollRestore } from "../../../hooks/useRememberedScroll";
import type { HldPart } from "../../../types";
import { revealSource } from "../useDocumentOutline";
import { leadingId, partRanges, signatureOf, sourceCandidates, type PartCandidate, type PartRange } from "./hldModel";

/** HLI-FR-UXHN: the hidden ID of a block of the document, or null. */
function markerIdOf(node: PmNode): string | null {
  const raw = node.attrs.idMarker as string | null | undefined;
  return raw ? (/<!--\s*id:\s*(\S+?)\s*-->/.exec(raw)?.[1] ?? null) : null;
}

/** The bold text that starts a text block, or null. */
function boldStart(node: PmNode): string | null {
  let text = "";
  for (let i = 0; i < node.childCount && node.child(i).marks.some((m) => m.type.name === "bold"); i += 1) {
    text += node.child(i).textContent;
  }
  return text.trim() === "" ? null : text;
}

/** The place that a text block can start, or null. `end` of a heading is set by the caller. */
function candidateOf(doc: PmNode, node: PmNode, pos: number, parent: PmNode | null): PartCandidate | null {
  const id = leadingId(node.textContent);
  if (node.type.name === "heading") {
    return { signature: signatureOf(true, id ?? markerIdOf(node), node.textContent), start: pos, end: doc.content.size };
  }
  const kind = parent?.type.name ?? "";
  if ((kind === "listItem" || kind === "taskItem") && parent?.firstChild === node) {
    const bold = boldStart(node);
    const held = id ?? (bold === null ? null : markerIdOf(node));
    if (held === null && bold === null) return null;
    return { signature: signatureOf(false, held, bold ?? ""), start: pos - 1, end: pos - 1 + parent.nodeSize };
  }
  if (id === null) return null;
  const signature = signatureOf(false, id, "");
  if (kind === "tableCell" || kind === "tableHeader") {
    const at = doc.resolve(pos);
    const row = at.depth - 1;
    return at.index(row) === 0 ? { signature, start: at.before(row), end: at.after(row) } : null;
  }
  return { signature, start: pos, end: pos + node.nodeSize };
}

/** The places of the rich document that can start a part. A code block holds none. */
function richCandidates(doc: PmNode): PartCandidate[] {
  const out: PartCandidate[] = [];
  const open: { level: number; candidate: PartCandidate }[] = [];
  doc.descendants((node, pos, parent) => {
    if (!node.isTextblock) return true;
    if (node.type.name === "codeBlock") return false;
    if (node.type.name === "heading") {
      const level = node.attrs.level as number;
      while (open.length > 0 && open[open.length - 1].level >= level) open.pop()!.candidate.end = pos;
    }
    const candidate = candidateOf(doc, node, pos, parent);
    if (candidate) {
      out.push(candidate);
      if (node.type.name === "heading") open.push({ level: node.attrs.level as number, candidate });
    }
    return false;
  });
  return out;
}

/** The editing surface that shows the file. */
export interface Surface {
  editor: TiptapEditor | null;
  textarea: HTMLTextAreaElement | null;
  mode: "wysiwyg" | "text";
  /** The text of the file, which the source surface shows. */
  source: string;
}

/** The candidates of a document or a text, read once for each. */
const richRead = new WeakMap<PmNode, PartCandidate[]>();
let textRead: { source: string; candidates: PartCandidate[] } = { source: "", candidates: [] };

/** Where each part of `parts` stands on the surface. */
export function surfaceRanges(surface: Surface, parts: readonly HldPart[]): PartRange[] {
  if (surface.mode === "text") {
    if (textRead.source !== surface.source) {
      textRead = { source: surface.source, candidates: sourceCandidates(surface.source) };
    }
    return partRanges(textRead.candidates, parts);
  }
  const doc = surface.editor?.state.doc;
  if (!doc) return [];
  let candidates = richRead.get(doc);
  if (!candidates) richRead.set(doc, (candidates = richCandidates(doc)));
  return partRanges(candidates, parts);
}

/** The offset of the caret, or null where the surface is not there. */
export function caretOf(surface: Surface): number | null {
  if (surface.mode === "text") return surface.textarea?.selectionStart ?? null;
  return surface.editor?.state.selection.from ?? null;
}

/** The selected text with the offset where it starts, or null where nothing is selected. */
export function selectedText(surface: Surface): { text: string; offset: number } | null {
  if (surface.mode === "text") {
    const el = surface.textarea;
    if (!el || el.selectionStart === el.selectionEnd) return null;
    const text = el.value.slice(el.selectionStart, el.selectionEnd);
    return text.trim() === "" ? null : { text, offset: el.selectionStart };
  }
  const state = surface.editor?.state;
  if (!state || state.selection.empty) return null;
  const { from, to } = state.selection;
  const text = state.doc.textBetween(from, to, "\n");
  return text.trim() === "" ? null : { text, offset: from };
}

/** HPN-FR-HCWD: put the caret at the start of a part and scroll it into view. */
export function revealRange(surface: Surface, range: PartRange): boolean {
  if (surface.mode === "text") {
    return surface.textarea ? revealSource(surface.textarea, range.start) : false;
  }
  if (!surface.editor) return false;
  const { view } = surface.editor;
  view.dispatch(view.state.tr.setSelection(TextSelection.near(view.state.doc.resolve(range.start + 1))));
  view.focus();
  endScrollRestore(view.dom);
  const dom = view.nodeDOM(range.start);
  if (dom instanceof HTMLElement && typeof dom.scrollIntoView === "function") {
    dom.scrollIntoView({ behavior: "smooth", block: "start" });
  }
  return true;
}
