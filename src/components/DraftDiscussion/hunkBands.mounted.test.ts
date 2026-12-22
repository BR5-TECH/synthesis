// @vitest-environment jsdom
/**
 * The band of a removal, drawn in a real editing surface
 * (`../../../specifications/ui/DCR-draft-change-review.md` DCR-FR-07,
 * DCR-FR-FEEY, DCR-FR-LVXV).
 *
 * jsdom draws nothing, so these check what ProseMirror puts on the document's
 * own blocks: which blocks take a band, which words are struck, and that a
 * band is not taken for a change of its own.
 */
import { afterEach, describe, expect, it } from "vitest";
import { Editor } from "@tiptap/react";

import { markdownExtensions } from "../markdownFidelity";
import { bandBlocks } from "./hunkBands";
import {
  HunkDecorations,
  hunkDecorationKey,
  type DecoratedHunk,
  type HunkDecorationPayload,
} from "./hunkDecorations";

const editors: Editor[] = [];

afterEach(() => {
  for (const editor of editors.splice(0)) editor.destroy();
  document.body.innerHTML = "";
});

function prompt(markdown: string): Editor {
  const element = document.createElement("div");
  document.body.append(element);
  const editor = new Editor({
    element,
    extensions: markdownExtensions([HunkDecorations]),
    content: markdown,
  });
  editors.push(editor);
  return editor;
}

function push(editor: Editor, payload: HunkDecorationPayload): void {
  editor.view.dispatch(editor.state.tr.setMeta(hunkDecorationKey, payload));
}

/** The document range of `text`, which must occur once. */
function rangeOf(editor: Editor, text: string): { from: number; to: number } {
  let found: { from: number; to: number } | null = null;
  editor.state.doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return;
    const at = node.text.indexOf(text);
    if (at >= 0) found = { from: pos + at, to: pos + at + text.length };
  });
  if (!found) throw new Error(`"${text}" is not in the prompt`);
  return found;
}

function hunk(over: Partial<DecoratedHunk>): DecoratedHunk {
  return {
    id: "h1",
    kind: "replace",
    state: "pending",
    from: 1,
    to: 1,
    after: "New text.",
    lost: false,
    position: 1,
    total: 1,
    agent: "Helga",
    editable: true,
    ...over,
  };
}

const bands = (editor: Editor) => [...editor.view.dom.querySelectorAll<HTMLElement>(".hunk-band")];

describe("the band of a removal (DCR-FR-LVXV)", () => {
  it("DCR-FR-LVXV, DCR-FR-07: a whole removed paragraph is one band, marked whole", () => {
    const editor = prompt("Keep this.\n\nGo away now.\n\nKeep that.");
    const { from, to } = rangeOf(editor, "Go away now.");
    push(editor, { hunks: [hunk({ from, to })], focused: "h1" });
    const found = bands(editor);
    expect(found).toHaveLength(1);
    expect(found[0].tagName).toBe("P");
    expect(found[0].textContent).toBe("Go away now.");
    expect(found[0].classList.contains("hunk-band--whole")).toBe(true);
    // The struck words are still the document's own text, inside the band.
    expect(found[0].querySelector(".hunk--del")?.textContent).toBe("Go away now.");
  });

  it("DCR-FR-LVXV: a partial removal bands the whole paragraph and strikes only the removed words", () => {
    const editor = prompt("Keep this part. Remove this part.");
    const { from, to } = rangeOf(editor, "Remove this part.");
    push(editor, { hunks: [hunk({ from, to })], focused: null });
    const [band] = bands(editor);
    expect(band.textContent).toBe("Keep this part. Remove this part.");
    expect(band.classList.contains("hunk-band--whole")).toBe(false);
    const struck = [...band.querySelectorAll(".hunk--del")].map((el) => el.textContent).join("");
    expect(struck).toBe("Remove this part.");
  });

  it("DCR-FR-LVXV: a removal over two paragraphs bands both, as adjacent siblings", () => {
    const editor = prompt("First goes.\n\nSecond goes.\n\nThird stays.");
    const from = rangeOf(editor, "First goes.").from;
    const to = rangeOf(editor, "Second goes.").to;
    push(editor, { hunks: [hunk({ from, to })], focused: null });
    const found = bands(editor);
    expect(found.map((el) => el.textContent)).toEqual(["First goes.", "Second goes."]);
    expect(found[0].nextElementSibling).toBe(found[1]);
    // The first band paints the gap down to the second; the last band ends the
    // removal and paints nothing below it.
    expect(found.map((el) => el.classList.contains("hunk-band--joined"))).toEqual([true, false]);
  });

  it("DCR-FR-LVXV: two removed list items and a removed heading join into one band", () => {
    const editor = prompt("Keep.\n\n- one goes\n- two goes\n\n## Heading goes\n\nStays.");
    const from = rangeOf(editor, "one goes").from;
    const to = rangeOf(editor, "Heading goes").to;
    push(editor, { hunks: [hunk({ from, to })], focused: null });
    const found = bands(editor);
    expect(found.map((el) => el.textContent)).toEqual(["one goes", "two goes", "Heading goes"]);
    // The list items are not siblings, so the join is a class of each band and
    // not a sibling rule of the stylesheet.
    expect(found.map((el) => el.classList.contains("hunk-band--joined"))).toEqual([
      true,
      true,
      false,
    ]);
    expect(found[2].tagName).toBe("H2");
  });

  it("DCR-FR-LVXV: a removal that only meets a paragraph at its edge gives that paragraph no band", () => {
    const editor = prompt("Stays whole.\n\nGoes.");
    // From the end of the first paragraph to the end of the second.
    const from = rangeOf(editor, "Stays whole.").to;
    const to = rangeOf(editor, "Goes.").to;
    expect(bandBlocks(editor.state.doc, from, to).length).toBe(1);
    push(editor, { hunks: [hunk({ from, to })], focused: null });
    expect(bands(editor).map((el) => el.textContent)).toEqual(["Goes."]);
  });

  it("DCR-FR-LVXV: a list item paragraph takes the band, inside its list item", () => {
    const editor = prompt("- one\n- two goes\n- three");
    const { from, to } = rangeOf(editor, "two goes");
    push(editor, { hunks: [hunk({ from, to })], focused: null });
    const [band] = bands(editor);
    expect(band.textContent).toBe("two goes");
    expect(band.closest("li")).not.toBeNull();
    // DCR-FR-FEEY: the band goes out past the indent of its list.
    expect(band.style.getPropertyValue("--hunk-lists")).toBe("1");
    expect(band.style.getPropertyValue("--hunk-quotes")).toBe("0");
  });

  it("DCR-FR-FEEY: a band in a nested list and in a quote counts each indent, and a top-level band counts none", () => {
    const editor = prompt("Top goes.\n\n- outer\n  - inner goes\n\n> quoted goes");
    const top = rangeOf(editor, "Top goes.");
    const inner = rangeOf(editor, "inner goes");
    const quoted = rangeOf(editor, "quoted goes");
    push(editor, {
      hunks: [
        hunk({ id: "h1", ...top }),
        hunk({ id: "h2", ...inner }),
        hunk({ id: "h3", ...quoted }),
      ],
      focused: null,
    });
    const indent = (el: HTMLElement) => [
      el.style.getPropertyValue("--hunk-lists"),
      el.style.getPropertyValue("--hunk-quotes"),
    ];
    expect(bands(editor).map(indent)).toEqual([
      ["0", "0"],
      ["2", "0"],
      ["0", "1"],
    ]);
    // The proposed block of a change in a list goes out as far as its band.
    const added = [...editor.view.dom.querySelectorAll<HTMLElement>(".hunk--add")];
    expect(added.map(indent)).toEqual([
      ["0", "0"],
      ["2", "0"],
      ["0", "1"],
    ]);
  });

  it("DCR-FR-LVXV: a pure deletion puts its chip space right after its band", () => {
    const editor = prompt("Goes.\n\nStays.");
    const { from, to } = rangeOf(editor, "Goes.");
    push(editor, { hunks: [hunk({ kind: "del", from, to, after: null })], focused: "h1" });
    const [band] = bands(editor);
    expect(band.nextElementSibling?.classList.contains("hunk--del-foot")).toBe(true);
    // The band paints the gap down to the foot, and both carry the focus.
    expect(band.classList.contains("hunk-band--joined")).toBe(true);
    expect(band.getAttribute("data-band-focused")).toBe("true");
    expect((band.nextElementSibling as HTMLElement).dataset.focused).toBe("true");
  });

  it("DCR-FR-FEEY: the foot of a deletion in a list goes out past the indent of its list", () => {
    const editor = prompt("- one\n- two goes\n- three");
    const { from, to } = rangeOf(editor, "two goes");
    push(editor, { hunks: [hunk({ kind: "del", from, to, after: null })], focused: null });
    const foot = editor.view.dom.querySelector<HTMLElement>(".hunk--del-foot");
    expect(foot?.style.getPropertyValue("--hunk-lists")).toBe("1");
  });

  it("DCR-FR-07: a held hunk's band takes the held tone", () => {
    const editor = prompt("Held words.");
    const { from, to } = rangeOf(editor, "Held words.");
    push(editor, { hunks: [hunk({ from, to, state: "discussing" })], focused: null });
    expect(bands(editor)[0].classList.contains("hunk--discussing")).toBe(true);
  });

  it("DCR-FR-12: the band of the change under review is marked, and is not taken for a change", () => {
    const editor = prompt("Under review.");
    const { from, to } = rangeOf(editor, "Under review.");
    push(editor, { hunks: [hunk({ from, to })], focused: "h1" });
    const [band] = bands(editor);
    expect(band.dataset.bandFocused).toBe("true");
    // The chip, the gutter map, and the scroll find a change by these.
    expect(band.hasAttribute("data-hunk")).toBe(false);
    expect(band.hasAttribute("data-focused")).toBe(false);
  });

  it("DCR-FR-05: an insertion and an accepted hunk draw no band", () => {
    const editor = prompt("Text.");
    const { from, to } = rangeOf(editor, "Text.");
    push(editor, {
      hunks: [
        hunk({ id: "a", kind: "add", from: to, to }),
        hunk({ id: "b", from, to, state: "accepted" }),
      ],
      focused: null,
    });
    expect(bands(editor)).toHaveLength(0);
  });

  it("DCR-FR-JKVA: a diagram fence gets no band of its own", () => {
    const editor = prompt("Intro.\n\n```mermaid\ngraph TD\nA-->B\n```\n\nOutro.");
    expect(bandBlocks(editor.state.doc, 0, editor.state.doc.content.size).length).toBe(2);
  });
});
