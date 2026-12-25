/**
 * The hidden ID of an HLD feature on the WYSIWYG surface (EDT-FR-CJCF,
 * EDT-FR-EDQB): the comment `<!-- id: <ID> -->` after the bold text that starts
 * a list item, or at the end of a heading (`HLI-hld-index.md` HLI-FR-PRNP).
 *
 * The marker is an attribute of its paragraph or heading, not text. So the
 * surface shows nothing for it, the caret passes it, and an edit beside it
 * keeps it. Only the removal of the block removes it. It is written back with
 * the bytes it was read with, the space before it included.
 */
import { Extension } from "@tiptap/react";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import type { EditorState, Transaction } from "@tiptap/pm/state";
import { Fragment, type Node as PMNode } from "@tiptap/pm/model";

import { hiddenIdOf, idOfMarker } from "../markdown/markers";

const MARKED_TYPES = ["paragraph", "heading"] as const;
const ATTRIBUTE = "data-id-marker";

type NodeSerializer = (state: unknown, node: PMNode, parent: PMNode, index: number) => void;

/** HLI-FR-PRNP: the feature ID that a block of the document hides, or null. */
export function hiddenIdOfNode(node: PMNode): string | null {
  const raw = node.attrs.idMarker as string | null | undefined;
  return raw ? idOfMarker(raw.trim()) : null;
}

/** The block that takes the marker `span`, or null where it is an ordinary comment. */
function ownerOf(span: Element): { owner: HTMLElement; title: string } | null {
  const owner = span.parentElement;
  if (!owner) return null;
  const before: ChildNode[] = [];
  for (let node = span.previousSibling; node; node = node.previousSibling) before.unshift(node);
  if (/^H[1-6]$/.test(owner.tagName)) {
    for (let node = span.nextSibling; node; node = node.nextSibling) {
      if ((node.textContent ?? "").trim() !== "" || node.nodeType === 1) return null;
    }
    return { owner, title: before.map((n) => n.textContent ?? "").join("") };
  }
  const item = owner.tagName === "LI" ? owner : owner.parentElement;
  if (item?.tagName !== "LI") return null;
  if (owner !== item && (owner.tagName !== "P" || item.firstElementChild !== owner)) return null;
  const [bold, ...rest] = before.filter((n) => n.nodeType === 1 || (n.textContent ?? "").trim() !== "");
  if (!(bold instanceof Element) || bold.tagName !== "STRONG" || rest.length > 0) return null;
  return { owner, title: bold.textContent ?? "" };
}

/** The inline content that starts the item, in a paragraph that can carry the attribute. */
function paragraphOf(owner: HTMLElement): HTMLElement {
  if (owner.tagName !== "LI") return owner;
  // A paragraph makes a list loose, unless the list says that it is tight.
  for (let list = owner.closest("ul, ol"); list; list = list.parentElement?.closest("ul, ol") ?? null) {
    if (!list.hasAttribute("data-tight") && !list.querySelector("p")) list.setAttribute("data-tight", "true");
  }
  const paragraph = owner.ownerDocument.createElement("p");
  const blocks = /^(UL|OL|P|PRE|BLOCKQUOTE|TABLE|DIV|HR|H[1-6])$/;
  while (owner.firstChild && !(owner.firstChild instanceof Element && blocks.test(owner.firstChild.tagName))) {
    paragraph.appendChild(owner.firstChild);
  }
  owner.insertBefore(paragraph, owner.firstChild);
  return paragraph;
}

/** EDT-FR-CJCF: move each ID marker from the text onto its block. */
function attachIdMarkers(element: HTMLElement): void {
  for (const span of Array.from(element.querySelectorAll("span[data-md-comment-inline]"))) {
    const raw = span.getAttribute("data-raw") ?? "";
    if (idOfMarker(raw) === null) continue;
    const found = ownerOf(span);
    if (!found || hiddenIdOf(raw, found.title) === null) continue;
    const text = span.previousSibling;
    let space = "";
    if (text?.nodeType === 3) {
      const value = text.textContent ?? "";
      space = /\s*$/.exec(value)![0];
      text.textContent = value.slice(0, value.length - space.length);
    }
    const block = paragraphOf(found.owner);
    if (block.hasAttribute(ATTRIBUTE)) continue;
    block.setAttribute(ATTRIBUTE, space + raw);
    span.remove();
  }
}

/** EDT-FR-CJCF: the block as the file holds it, with its marker in the text. */
function withMarkerInText(node: PMNode): PMNode {
  const raw = node.attrs.idMarker as string | null;
  const type = node.type.schema.nodes.htmlCommentInline;
  if (!raw || !type) return node;
  let at = node.childCount;
  if (node.type.name === "paragraph" && node.firstChild?.marks.some((m) => m.type.name === "bold")) {
    at = 0;
    while (at < node.childCount && node.child(at).marks.some((m) => m.type.name === "bold")) at += 1;
  }
  const children: PMNode[] = [];
  node.forEach((child) => children.push(child));
  children.splice(at, 0, type.create({ raw: at === 0 ? raw.trimStart() : raw }));
  return node.copy(Fragment.from(children));
}

/**
 * EDT-FR-EDQB: a split of a marked block copies its attributes to both parts.
 * One part keeps the marker: the first one, or the second one where the caret
 * was at the start of the block and so the first one is empty.
 */
function keepOneMarker(old: EditorState, state: EditorState): Transaction | null {
  const { parent } = old.selection.$from;
  const raw = parent.attrs.idMarker as string | null | undefined;
  if (!raw || state.selection.$from.depth === 0) return null;
  const caret = state.selection.$from.before();
  let first = -1;
  state.doc.nodesBetween(0, caret, (node, pos) => {
    if (node.isTextblock && pos < caret) first = pos;
  });
  const start = first < 0 ? null : state.doc.nodeAt(first);
  const rest = state.selection.$from.parent;
  if (start?.attrs.idMarker !== raw || rest.attrs.idMarker !== raw) return null;
  // Two blocks that are not the parts of the old one are two copies of an item.
  if (start.textContent + rest.textContent !== parent.textContent) return null;
  return state.tr.setNodeAttribute(start.childCount === 0 ? first : caret, "idMarker", null);
}

export const IdMarkers = Extension.create({
  name: "markdownIdMarkers",
  // After the block alignment (priority 40), whose serializers it wraps.
  priority: 30,
  addGlobalAttributes() {
    return [
      {
        types: [...MARKED_TYPES],
        attributes: {
          idMarker: {
            default: null,
            // The new block of a split is no feature yet.
            keepOnSplit: false,
            parseHTML: (element: HTMLElement) => element.getAttribute(ATTRIBUTE),
            renderHTML: (attributes: { idMarker?: string | null }) =>
              attributes.idMarker ? { [ATTRIBUTE]: attributes.idMarker } : {},
          },
        },
      },
    ];
  },
  addStorage() {
    return { markdown: { parse: { updateDOM: attachIdMarkers } } };
  },
  onBeforeCreate() {
    const serializer = (this.editor.storage as { markdown?: { serializer?: object } }).markdown?.serializer;
    if (!serializer) return;
    // The alignment markers define an own getter. Without it, the class has one.
    const getter = (
      Object.getOwnPropertyDescriptor(serializer, "nodes") ??
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(serializer), "nodes")
    )?.get;
    if (!getter) return;
    Object.defineProperty(serializer, "nodes", {
      configurable: true,
      get() {
        const nodes = getter.call(this) as Record<string, NodeSerializer>;
        for (const type of MARKED_TYPES) {
          const inner = nodes[type];
          if (!inner) continue;
          nodes[type] = (state, node, parent, index) => inner(state, withMarkerInText(node), parent, index);
        }
        return nodes;
      },
    });
  },
  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey("markdownIdMarkerSplit"),
        appendTransaction: (transactions, old, state) =>
          transactions.some((tr) => tr.docChanged) ? keepOneMarker(old, state) : null,
      }),
    ];
  },
});
