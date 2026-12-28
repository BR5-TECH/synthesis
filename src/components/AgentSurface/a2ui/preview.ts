/**
 * The preview of a document card (`ASF-agent-surfaces.md` ASF-FR-CXJD): the
 * start of a Markdown text, in whole blocks.
 */
import { buildDocument, type DocNode, type ListNode } from "../../DocumentViewer/markdownStructure";

/** ASF-FR-CXJD: the preview ends with the block that reaches this many characters. */
const PREVIEW_CHARS = 1_500;

function listSize(list: ListNode): number {
  return list.items.reduce(
    (sum, item) => sum + item.text.length + item.children.reduce((s, c) => s + listSize(c), 0),
    0,
  );
}

function sizeOf(node: DocNode): number {
  switch (node.kind) {
    case "frontmatter":
      return node.text.length;
    case "list":
      return listSize(node.list);
    case "table":
      return [node.header ?? [], ...node.rows].flat().join("").length;
    default:
      return node.block.text.length;
  }
}

const plain = (text: string) => text.replace(/[*_`]/g, "").trim().toLowerCase();

/** The first blocks of `source`, and whether they leave a part of it out. */
export function previewOf(source: string, title: string): { nodes: DocNode[]; cut: boolean } {
  const all = buildDocument(source).filter((node) => node.kind !== "frontmatter");
  const first = all[0];
  const repeats =
    first?.kind === "block" &&
    first.block.kind === "heading" &&
    plain(first.block.text) === plain(title);
  const body = repeats ? all.slice(1) : all;
  let size = 0;
  const end = body.findIndex((node) => (size += sizeOf(node)) >= PREVIEW_CHARS);
  const nodes = end === -1 ? body : body.slice(0, end + 1);
  return { nodes, cut: nodes.length < body.length };
}
