/**
 * `EDT-editor.md` EDT-FR-QHVR – EDT-FR-NXUD: a Gherkin fence on a rich surface
 * shows its keywords, its comment lines, and its other tokens in their
 * treatments.
 *
 * The fence stays an ordinary `codeBlock` node. The highlighting is
 * **decorations** only: it adds no node and changes no byte, so a render never
 * marks the artifact dirty and is never an undo step (EDT-FR-NXUD, on the terms
 * of EDT-FR-CQBG). The set is built again from the document after each change,
 * so it follows an edit, an undo, a redo, and a reload.
 */
import { Extension } from "@tiptap/react";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";

import { logDebug } from "../logging";
import { gherkinTokenClass, isGherkinFence } from "../state/gherkin";
import { tokenize } from "../state/syntaxHighlight";

/** The value of `data-highlight` on the `<pre>` of a Gherkin fence. */
export const GHERKIN_HIGHLIGHT = "gherkin";

/** One token of a fence, in the coordinates of the fence text. */
interface FenceToken {
  from: number;
  to: number;
  className: string;
}

export const gherkinHighlightKey = new PluginKey<DecorationSet>("synthesisGherkin");

/**
 * The tokens of one fence node. A node is immutable, so its tokens are kept for
 * as long as the node lives: a keystroke tokenises only the fence it changed.
 */
const tokensOfNode = new WeakMap<PMNode, readonly FenceToken[]>();

function fenceTokens(node: PMNode, onFailure: () => void): readonly FenceToken[] {
  const known = tokensOfNode.get(node);
  if (known) return known;
  const text = node.textContent;
  const spans = tokenize(text, GHERKIN_HIGHLIGHT);
  // An empty fence has nothing to tokenise. Any other null is a failure: the
  // fence then shows plain, which is a complete reading of it.
  if (spans === null && text !== "") onFailure();
  const tokens = (spans ?? []).map((span) => ({
    from: span.start,
    to: span.end,
    className: gherkinTokenClass(span.role, text.slice(span.start, span.end)),
  }));
  tokensOfNode.set(node, tokens);
  return tokens;
}

/** EDT-FR-QHVR: the decorations of every Gherkin fence of `doc`. */
function buildDecorations(doc: PMNode, onFailure: () => void): DecorationSet {
  const decorations: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (node.type.name === "codeBlock") {
      if (isGherkinFence(node.attrs.language)) {
        decorations.push(
          Decoration.node(pos, pos + node.nodeSize, { "data-highlight": GHERKIN_HIGHLIGHT }),
        );
        const start = pos + 1;
        for (const token of fenceTokens(node, onFailure)) {
          decorations.push(
            Decoration.inline(start + token.from, start + token.to, { class: token.className }),
          );
        }
      }
      return false;
    }
    // A textblock holds no fence; anything else (a list, a quote) may.
    return !node.isTextblock;
  });
  return decorations.length === 0 ? DecorationSet.empty : DecorationSet.create(doc, decorations);
}

/** EDT-FR-QHVR: Gherkin highlighting on each rich surface. */
export const GherkinHighlight = Extension.create({
  name: "gherkinHighlight",

  addProseMirrorPlugins() {
    // One debug record for each surface, so a fence that fails on each
    // keystroke does not fill the log buffer.
    let reported = false;
    const onFailure = () => {
      if (reported) return;
      reported = true;
      logDebug(["frontend"], "gherkin fence not tokenised; shown plain", {});
    };
    return [
      new Plugin<DecorationSet>({
        key: gherkinHighlightKey,
        state: {
          init: (_config, state) => buildDecorations(state.doc, onFailure),
          apply: (tr, previous) => (tr.docChanged ? buildDecorations(tr.doc, onFailure) : previous),
        },
        props: {
          decorations: (state) => gherkinHighlightKey.getState(state),
        },
      }),
    ];
  },
});
