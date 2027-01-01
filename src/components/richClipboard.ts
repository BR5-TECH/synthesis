/**
 * The two clipboard flavours a copy or a cut from a WYSIWYG surface writes
 * (EDT-FR-PAZL).
 *
 * - `text/plain` is the Markdown of the selection, from the same serializer a
 *   save uses (EDT-FR-VPQG). A plain-text target gets the formatting as
 *   Markdown, not as bare text.
 * - `text/html` is semantic HTML (EDT-FR-ZFCW). The nodes that show editor
 *   chrome, the vertical breaks and the comment chips, write no visible text.
 *   They and the alignment markers carry their source in data attributes, so a
 *   paste into a WYSIWYG surface reads them back with their bytes (EDT-FR-GUQY).
 *
 * Paste is not changed here (EDT-FR-XTBS).
 */
import { Extension } from "@tiptap/react";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { DOMSerializer, Fragment } from "@tiptap/pm/model";
import type { DOMOutputSpec, Node as PMNode, Schema, Slice } from "@tiptap/pm/model";
import { logWarn } from "../logging";
import { ALIGNABLE_TYPES } from "./markdownMarkup";

type ToDOM = (node: PMNode) => DOMOutputSpec;

type MarkdownStorage = {
  markdown?: { serializer?: { serialize: (content: Fragment) => string } };
};

/**
 * The single textblock a slice lies inside, or null when the slice holds more
 * than one block. `open` tells whether the slice starts and ends inside that
 * block, rather than holding the whole block as a node.
 */
function singleTextblock(slice: Slice): { block: PMNode; open: boolean } | null {
  let content = slice.content;
  let depth = Math.min(slice.openStart, slice.openEnd);
  while (content.childCount === 1) {
    const child = content.firstChild as PMNode;
    if (child.isTextblock) return { block: child, open: depth > 0 };
    if (depth <= 0) return null;
    content = child.content;
    depth -= 1;
  }
  return null;
}

/**
 * EDT-FR-VPQG: the Markdown of a copied slice. Text inside one code block is
 * that text with no fence. A slice inside one other textblock is that block
 * alone, as the rich-text flavour shows it, so a few words of a list item copy
 * with no list marker.
 */
export function sliceToMarkdown(slice: Slice, storage: unknown): string {
  const serializer = (storage as MarkdownStorage | null | undefined)?.markdown?.serializer;
  if (!serializer) return "";
  const single = singleTextblock(slice);
  if (single?.open && single.block.type.spec.code) return single.block.textContent;
  let content = slice.content;
  if (single) {
    const { block } = single;
    // Words inside a block are not the block, so no marker of its alignment and
    // no ID of an HLD feature is written (HLI-FR-UXHN).
    const marked = block.attrs.align || block.attrs.idMarker;
    const plain = {
      ...block.attrs,
      ...("align" in block.attrs ? { align: null, alignRaw: null } : {}),
      ...("idMarker" in block.attrs ? { idMarker: null } : {}),
    };
    content = Fragment.from(
      single.open && marked ? block.type.create(plain, block.content, block.marks) : block,
    );
  }
  return serializer.serialize(content).replace(/\n+$/, "");
}

/** The attributes of a DOM output spec, with `extra` merged in. */
function withAttributes(spec: DOMOutputSpec, extra: Record<string, string>): DOMOutputSpec {
  if (!Array.isArray(spec)) return spec;
  const [tag, second, ...rest] = spec as unknown as [string, unknown, ...unknown[]];
  const hasAttributes =
    second !== null &&
    typeof second === "object" &&
    !Array.isArray(second) &&
    !(typeof Node !== "undefined" && second instanceof Node);
  if (hasAttributes) {
    const attributes = { ...(second as Record<string, string>), ...extra };
    // A style the node writes itself, such as column widths, is kept.
    const style = (second as Record<string, unknown>).style;
    if (typeof style === "string" && style.trim() && extra.style) {
      attributes.style = `${style.trim().replace(/;?$/, ";")} ${extra.style}`;
    }
    return [tag, attributes, ...rest] as unknown as DOMOutputSpec;
  }
  const tail = second === undefined ? rest : [second, ...rest];
  return [tag, extra, ...tail] as unknown as DOMOutputSpec;
}

function rawAttribute(node: PMNode): Record<string, string> {
  const raw = node.attrs.raw;
  return typeof raw === "string" ? { "data-raw": raw } : {};
}

/**
 * EDT-FR-ZFCW / EDT-FR-GUQY: the serializer of the rich-text flavour. It is the
 * schema's own serializer, with the chrome nodes written as empty carriers of
 * their source and each aligned block given its alignment as a style. The
 * chrome nodes are the only nodes that write `contenteditable`, so the
 * flavour has no editing attribute.
 */
export function clipboardDOMSerializer(schema: Schema): DOMSerializer {
  const base = DOMSerializer.fromSchema(schema);
  const nodes: Record<string, ToDOM> = { ...(base.nodes as Record<string, ToDOM>) };
  if (schema.nodes.image) {
    // The element on the surface has no destination as its `src` (`HostedImage`).
    nodes.image = (node) => {
      const { src, alt, title } = node.attrs as Record<string, string | null>;
      return ["img", { src, alt, title }];
    };
  }
  if (schema.nodes.verticalBreak) {
    nodes.verticalBreak = (node) => [
      "div",
      { "data-md-break": "", "data-level": String(node.attrs.level), ...rawAttribute(node) },
    ];
  }
  if (schema.nodes.htmlComment) {
    nodes.htmlComment = (node) => ["div", { "data-md-comment": "", ...rawAttribute(node) }];
  }
  if (schema.nodes.htmlCommentInline) {
    nodes.htmlCommentInline = (node) => [
      "span",
      { "data-md-comment-inline": "", ...rawAttribute(node) },
    ];
  }
  for (const type of ALIGNABLE_TYPES) {
    const inner = nodes[type];
    if (!inner) continue;
    nodes[type] = (node) => {
      const spec = inner(node);
      const align = node.attrs.align;
      if (align !== "center" && align !== "right") return spec;
      const extra: Record<string, string> = { style: `text-align: ${align}` };
      if (typeof node.attrs.alignRaw === "string") extra["data-align-raw"] = node.attrs.alignRaw;
      return withAttributes(spec, extra);
    };
  }
  const serializer = new DOMSerializer(nodes, base.marks);
  return serializer;
}

const richClipboardKey = new PluginKey("richClipboard");

/** EDT-FR-PAZL: the two clipboard flavours of every WYSIWYG surface. */
export const RichClipboard = Extension.create({
  name: "richClipboard",
  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: richClipboardKey,
        props: {
          clipboardTextSerializer(slice) {
            try {
              return sliceToMarkdown(slice, editor.storage);
            } catch (error) {
              // An empty string makes the view write the bare text instead.
              logWarn(["frontend"], "a copy could not be written as Markdown", {
                error: error instanceof Error ? error.name : typeof error,
              });
              return "";
            }
          },
          clipboardSerializer: clipboardDOMSerializer(editor.schema),
        },
      }),
    ];
  },
});
