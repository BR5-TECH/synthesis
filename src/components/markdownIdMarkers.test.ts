// @vitest-environment jsdom
/**
 * The hidden ID of an HLD feature on the WYSIWYG surface (EDT-FR-CJCF,
 * EDT-FR-EDQB): nothing shows, the bytes stay, and an edit keeps it.
 */
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { Editor } from "@tiptap/react";
import { TextSelection } from "@tiptap/pm/state";

import { resetLogBufferForTest } from "../logging";
import { press } from "../test/richEditorFixtures";
import { richFeatureAtCaret, titledBlockFinder } from "./Editor/hld/hldSurface";
import { getMarkdown, markdownExtensions } from "./markdownFidelity";

let editor: Editor | null = null;

beforeEach(() => resetLogBufferForTest());
afterEach(() => {
  editor?.destroy();
  editor = null;
  document.body.innerHTML = "";
});

function mount(content: string): Editor {
  const element = document.createElement("div");
  document.body.appendChild(element);
  editor = new Editor({ element, extensions: markdownExtensions(), content });
  return editor;
}

/** Put the caret `offset` characters after the start of `text`. */
function caretAt(e: Editor, text: string, offset = 0): void {
  let at = -1;
  e.state.doc.descendants((node, pos) => {
    const found = node.isText ? node.text!.indexOf(text) : -1;
    if (at < 0 && found >= 0) at = pos + found + offset;
  });
  if (at < 0) throw new Error(`no text ${text}`);
  e.view.dispatch(e.state.tr.setSelection(TextSelection.create(e.state.doc, at)));
}

const LIST = "- **Capture.** <!-- id: FA-1 --> The card.\n- **Payouts.** The funds.";

describe("the ID marker", () => {
  it.each([
    ["a list item", LIST],
    ["a spelling of its own", "- **Capture.**  <!--id:FA-1--> The card."],
    ["a loose list with a nested one", "- **Capture.** <!-- id: FA-1 --> The card.\n\n  - A point.\n\n- Next."],
    ["a tight nested list", "- Outer\n  - **Capture.** <!-- id: FA-1 --> The card.\n  - Next\n- Last"],
    ["an item with a list under it", "- **Capture.** <!-- id: FA-1 --> The card.\n  - A point.\n  - A second."],
    ["a heading", "### Alerts <!-- id: FA-3 -->\n\nText."],
    ["an aligned heading", "<!-- center -->\n### Alerts <!-- id: FA-3 -->\n\nText."],
  ])("EDT-FR-CJCF: %s shows no chip and no text, and keeps its bytes", (_name, source) => {
    const e = mount(source);
    expect(e.view.dom.querySelector("[data-md-chip]")).toBeNull();
    expect(e.view.dom.textContent).not.toContain("id:");
    expect(getMarkdown(e)).toBe(source);
  });

  it.each([
    ["a visible ID", "- **FA-1 Capture.** <!-- id: FA-9 --> Text."],
    ["prose", "Some <!-- id: FA-1 --> prose."],
  ])("HLI-FR-TWFI, EDT-FR-UYPS: beside %s it is an ordinary comment", (_name, source) => {
    const e = mount(source);
    expect(e.view.dom.querySelectorAll("[data-md-chip]")).toHaveLength(1);
    expect(getMarkdown(e)).toBe(source);
  });

  it("EDT-FR-EDQB: typing and Backspace beside the marker keep it, and Enter gives the new item no ID", () => {
    const e = mount(LIST);
    caretAt(e, "Capture.", 8);
    e.commands.insertContent("X");
    e.commands.deleteRange({ from: e.state.selection.from - 2, to: e.state.selection.from });
    expect(getMarkdown(e)).toBe(LIST.replace("Capture.**", "Capture**"));
    caretAt(e, "The card.", 4);
    press(e, { key: "Enter", keyCode: 13 });
    expect(getMarkdown(e)).toContain("\n- card.");
    expect(getMarkdown(e).match(/id: FA-1/g)).toHaveLength(1);
    expect(getMarkdown(e)).toContain("**Capture** <!-- id: FA-1 --> The");
  });

  it("EDT-FR-EDQB: Enter at the start of the item moves the marker with its text", () => {
    const e = mount(LIST);
    caretAt(e, "Capture.");
    press(e, { key: "Enter", keyCode: 13 });
    expect(getMarkdown(e)).toContain("- **Capture.** <!-- id: FA-1 --> The card.");
    expect(getMarkdown(e).match(/id: FA-1/g)).toHaveLength(1);
  });

  it("EDT-FR-EDQB: the removal of the item removes the marker", () => {
    const e = mount(LIST);
    e.commands.deleteRange({ from: 1, to: 1 + e.state.doc.firstChild!.firstChild!.nodeSize });
    expect(getMarkdown(e)).toBe("- **Payouts.** The funds.");
  });
});

describe("the feature at the caret of the rich surface", () => {
  const ids = new Set(["FA-1"]);

  it("HLE-FR-PNUW, HLE-FR-TQZX: a hidden ID holds the caret, and the next item is not in the feature", () => {
    const e = mount(LIST);
    caretAt(e, "The card");
    expect(richFeatureAtCaret(e, ids)).toBe("FA-1");
    caretAt(e, "The funds");
    expect(richFeatureAtCaret(e, ids)).toBeNull();
  });

  it("HLE-FR-KWVJ: the titled block over the caret is found in the source, by its order among equal titles", () => {
    const source = "# HLD\n\n- **Alerts.** One.\n- **Alerts.** Two.\n\nLoose.";
    const e = mount(source);
    caretAt(e, "Two");
    expect(titledBlockFinder(e)(source)).toBe(source.lastIndexOf("- **Alerts"));
    caretAt(e, "Loose");
    expect(titledBlockFinder(e)(source)).toBeNull();
  });
});
