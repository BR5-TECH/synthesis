// @vitest-environment jsdom
/**
 * The clipboard flavours of a copy or a cut from a WYSIWYG surface
 * (EDT-FR-PAZL to EDT-FR-XTBS).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The failure path logs. A mock keeps the log buffer and its flush timer out
// of these tests.
vi.mock("../logging", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../logging")>()),
  logWarn: vi.fn(),
}));

import { Editor } from "@tiptap/react";
import { AllSelection, NodeSelection, TextSelection } from "@tiptap/pm/state";
import { Slice } from "@tiptap/pm/model";
import { destroyRichEditor, mountRichEditor } from "../test/richEditorFixtures";
import { logWarn } from "../logging";
import { getMarkdown, markdownExtensions } from "./markdownFidelity";
import { clipboardDOMSerializer, sliceToMarkdown } from "./richClipboard";

type Flavours = Record<string, string>;

/**
 * Send a clipboard event to the surface. jsdom has no DataTransfer, so the
 * event carries a stub that records what the surface writes.
 */
function clipboardEvent(ed: Editor, type: "copy" | "cut"): { data: Flavours; prevented: boolean } {
  const data: Flavours = {};
  const transfer = {
    setData: (format: string, value: string) => {
      data[format] = value;
    },
    clearData: () => {
      for (const key of Object.keys(data)) delete data[key];
    },
    getData: (format: string) => data[format] ?? "",
    types: [] as string[],
  };
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", { value: transfer });
  const prevented = !ed.view.dom.dispatchEvent(event);
  return { data, prevented };
}

const copy = (ed: Editor) => clipboardEvent(ed, "copy").data;

/** Send a paste of `data` to the surface, as the platform does. */
function paste(ed: Editor, data: Flavours): void {
  const transfer = {
    getData: (format: string) => data[format] ?? "",
    types: Object.keys(data),
    files: [] as File[],
    items: [] as DataTransferItem[],
  };
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", { value: transfer });
  ed.view.dom.dispatchEvent(event);
}

function selectAll(ed: Editor): void {
  ed.view.dispatch(ed.state.tr.setSelection(new AllSelection(ed.state.doc)));
}

/** Select the text from `start` to the end of `end`, both within the document's text. */
function selectText(ed: Editor, start: string, end: string): void {
  let from = -1;
  let to = -1;
  ed.state.doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return;
    const at = node.text.indexOf(start);
    if (from < 0 && at >= 0) from = pos + at;
    const endAt = node.text.indexOf(end);
    if (endAt >= 0) to = pos + endAt + end.length;
  });
  expect(from).toBeGreaterThanOrEqual(0);
  expect(to).toBeGreaterThan(from);
  ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, from, to)));
}

/** Parse HTML into a detached element, to assert on structure. */
function html(value: string): HTMLElement {
  const host = document.createElement("div");
  host.innerHTML = value;
  return host;
}

beforeEach(() => vi.mocked(logWarn).mockClear());
afterEach(() => destroyRichEditor());

describe("the plain-text flavour", () => {
  it("EDT-FR-PAZL, EDT-FR-VPQG: a copy of the whole document is its Markdown", () => {
    const source = [
      "# Title",
      "",
      "Some **bold**, *italic*, ~~gone~~, `code` and [a link](https://example.com).",
      "",
      "- one",
      "- two",
      "",
      "1. first",
      "2. second",
      "",
      "- [ ] open",
      "- [x] done",
      "",
      "> quoted",
      "",
      "```js",
      "let a = 1;",
      "```",
      "",
      "| a | b |",
      "| --- | --- |",
      "| 1 | 2 |",
    ].join("\n");
    const ed = mountRichEditor(source);
    selectAll(ed);
    expect(copy(ed)["text/plain"]).toBe(source);
  });

  it("EDT-FR-VPQG: a selection inside one paragraph keeps its inline marks", () => {
    const ed = mountRichEditor("Lead **bold** and *it* with [link](https://x.org) tail");
    selectText(ed, "ad", "li");
    expect(copy(ed)["text/plain"]).toBe("ad **bold** and *it* with [li](https://x.org)");
  });

  it("EDT-FR-VPQG: words inside a list item copy with no list marker", () => {
    const ed = mountRichEditor("- item **x** y\n- other");
    selectText(ed, "item", " y");
    expect(copy(ed)["text/plain"]).toBe("item **x** y");
  });

  it("EDT-FR-VPQG: a selection across list items keeps the list", () => {
    const ed = mountRichEditor("- alpha\n- beta\n- gamma");
    selectText(ed, "pha", "be");
    expect(copy(ed)["text/plain"]).toBe("- pha\n- be");
  });

  it("EDT-FR-VPQG: text inside one code block copies with no fence", () => {
    const ed = mountRichEditor("```js\nlet a = 1;\nlet b = 2;\n```");
    selectText(ed, "a = 1", "let b");
    expect(copy(ed)["text/plain"]).toBe("a = 1;\nlet b");
  });

  it("EDT-FR-VPQG: a selection from a paragraph into a code block keeps the fence", () => {
    const ed = mountRichEditor("Before\n\n```\nsome code\n```");
    selectText(ed, "Before", "some");
    expect(copy(ed)["text/plain"]).toBe("Before\n\n```\nsome\n```");
  });

  it("EDT-FR-VPQG: a whole code block selected as a node keeps its fence", () => {
    const ed = mountRichEditor("Before\n\n```js\nlet a = 1;\n```\n\nAfter");
    let at = -1;
    ed.state.doc.forEach((node, offset) => {
      if (node.type.name === "codeBlock") at = offset;
    });
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, at)));
    expect(copy(ed)["text/plain"]).toBe("```js\nlet a = 1;\n```");
  });

  it("EDT-FR-VPQG: words inside a heading copy as the heading, as the rich-text flavour shows them", () => {
    const ed = mountRichEditor("## A long heading");
    selectText(ed, "long", "head");
    const data = copy(ed);
    expect(data["text/plain"]).toBe("## long head");
    expect(html(data["text/html"]).querySelector("h2")?.textContent).toBe("long head");
  });

  it("EDT-FR-VPQG: words inside an aligned block copy with no alignment marker", () => {
    const ed = mountRichEditor("<!-- center -->\nCentered words");
    selectText(ed, "ent", "wor");
    expect(copy(ed)["text/plain"]).toBe("entered wor");
  });

  it("EDT-FR-VPQG, HLI-FR-PRNP: words inside a feature title copy with no ID, and the whole block keeps it", () => {
    const ed = mountRichEditor("### Retry policy <!-- id: FA-12 -->\n\nAfter");
    selectText(ed, "etry", "pol");
    expect(copy(ed)["text/plain"]).toBe("### etry pol");
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, 0)));
    expect(copy(ed)["text/plain"]).toBe("### Retry policy <!-- id: FA-12 -->");
  });

  it("EDT-FR-VPQG: a whole aligned block selected as a node keeps its marker", () => {
    const ed = mountRichEditor("<!-- center -->\n# Title\n\nAfter");
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, 0)));
    expect(copy(ed)["text/plain"]).toBe("<!-- center -->\n# Title");
  });

  it("EDT-FR-VPQG: a slice with no Markdown storage gives no Markdown", () => {
    const ed = mountRichEditor("Text");
    const slice = ed.state.doc.slice(1, 3);
    expect(sliceToMarkdown(slice, {})).toBe("");
    expect(sliceToMarkdown(slice, null)).toBe("");
    expect(sliceToMarkdown(Slice.empty, ed.storage)).toBe("");
  });

  it("EDT-FR-PAZL: a serializer failure logs and the plain text is the bare text", () => {
    const ed = mountRichEditor("Some **bold** text");
    const storage = ed.storage as unknown as { markdown: { serializer: { serialize: unknown } } };
    storage.markdown.serializer.serialize = () => {
      throw new Error("boom");
    };
    selectAll(ed);
    const data = copy(ed);
    expect(data["text/plain"]).toBe("Some bold text");
    expect(data["text/html"]).toContain("<strong>bold</strong>");
    expect(logWarn).toHaveBeenCalledWith(["frontend"], "a copy could not be written as Markdown", {
      error: "Error",
    });
  });

  it("EDT-FR-VPQG: text that looks like Markdown copies escaped, as a save writes it", () => {
    const ed = mountRichEditor("a \\*literal\\* star");
    selectAll(ed);
    expect(copy(ed)["text/plain"]).toBe("a \\*literal\\* star");
  });

  it("EDT-FR-VPQG, EDT-FR-GUQY: breaks, comments and alignment copy as their source", () => {
    const source =
      "<!-- center -->\nCentered\n\n<!-- %% -->\nText <!-- note --> end\n\n<!-- block note -->\n\nAfter";
    const ed = mountRichEditor(source);
    selectAll(ed);
    expect(copy(ed)["text/plain"]).toBe(getMarkdown(ed));
    expect(copy(ed)["text/plain"]).toBe(source);
  });
});

describe("the rich-text flavour", () => {
  it("EDT-FR-PAZL, EDT-FR-ZFCW: a copy writes semantic HTML", () => {
    const ed = mountRichEditor(
      [
        "## Heading",
        "",
        "Some **bold**, *italic*, ~~gone~~, `code` and [a link](https://example.com).",
        "",
        "- one",
        "  - nested",
        "",
        "1. first",
        "",
        "- [ ] open",
        "- [x] done",
        "",
        "> quoted",
        "",
        "```js",
        "let a = 1;",
        "```",
        "",
        "| a | b |",
        "| --- | --- |",
        "| 1 | 2 |",
        "",
        "![alt](https://example.com/i.png)",
      ].join("\n"),
    );
    selectAll(ed);
    const dom = html(copy(ed)["text/html"]);
    expect(dom.querySelector("h2")?.textContent).toBe("Heading");
    expect(dom.querySelector("strong")?.textContent).toBe("bold");
    expect(dom.querySelector("em")?.textContent).toBe("italic");
    expect(dom.querySelector("s")?.textContent).toBe("gone");
    expect(dom.querySelector("p > code")?.textContent).toBe("code");
    expect(dom.querySelector("a")?.getAttribute("href")).toBe("https://example.com");
    expect(dom.querySelector("ul > li > p")?.textContent).toBe("one");
    expect(dom.querySelector("ul > li > ul > li")?.textContent).toBe("nested");
    expect(dom.querySelector("ol > li")?.textContent).toBe("first");
    const boxes = Array.from(dom.querySelectorAll<HTMLInputElement>("li input[type=checkbox]"));
    expect(boxes.map((box) => box.hasAttribute("checked"))).toEqual([false, true]);
    expect(dom.querySelector("blockquote")?.textContent).toBe("quoted");
    expect(dom.querySelector("pre > code")?.textContent).toBe("let a = 1;");
    expect(dom.querySelector("table th")?.textContent).toBe("a");
    expect(dom.querySelector("table td")?.textContent).toBe("1");
    expect(dom.querySelector("img")?.getAttribute("src")).toBe("https://example.com/i.png");
  });

  it("EDT-FR-ZFCW, EDT-FR-85: a copy names the image that the surface itself does not load", () => {
    const ed = new Editor({
      extensions: markdownExtensions([], { imagesHosted: () => true }),
      content: "![a](https://example.com/i.png)",
    });
    expect(ed.view.dom.querySelector(`img[alt="a"]`)?.getAttribute("src")).toMatch(/^data:image\/gif/);
    const copied = clipboardDOMSerializer(ed.schema).serializeFragment(ed.state.doc.content);
    expect((copied as DocumentFragment).querySelector("img")?.getAttribute("src")).toBe(
      "https://example.com/i.png",
    );
    ed.destroy();
  });

  it("EDT-FR-ZFCW, EDT-FR-GUQY: an aligned block carries its alignment as a style and its marker as source", () => {
    const ed = mountRichEditor(
      [
        "<!-- right -->",
        "# Right",
        "",
        "<!--  center  -->",
        "Centered",
        "",
        "<!-- center -->",
        "- item",
        "",
        "<!-- right -->",
        "> quote",
        "",
        "<!-- center -->",
        "```",
        "code",
        "```",
        "",
        "Plain",
      ].join("\n"),
    );
    selectAll(ed);
    const dom = html(copy(ed)["text/html"]);
    const heading = dom.querySelector("h1");
    expect(heading?.style.textAlign).toBe("right");
    expect(heading?.getAttribute("data-align-raw")).toBe("<!-- right -->");
    const paragraphs = Array.from(dom.querySelectorAll<HTMLElement>(":scope > p"));
    expect(paragraphs[0].style.textAlign).toBe("center");
    expect(paragraphs[0].getAttribute("data-align-raw")).toBe("<!--  center  -->");
    expect(paragraphs[paragraphs.length - 1].textContent).toBe("Plain");
    expect(paragraphs[paragraphs.length - 1].style.textAlign).toBe("");
    expect(paragraphs[paragraphs.length - 1].hasAttribute("data-align-raw")).toBe(false);
    expect(dom.querySelector("ul")?.style.textAlign).toBe("center");
    expect(dom.querySelector("blockquote")?.style.textAlign).toBe("right");
    expect(dom.querySelector("pre")?.style.textAlign).toBe("center");
  });

  it("EDT-FR-ZFCW: an aligned table keeps the style it writes itself", () => {
    const ed = mountRichEditor("<!-- center -->\n| a | b |\n| --- | --- |\n| 1 | 2 |");
    selectAll(ed);
    const table = html(copy(ed)["text/html"]).querySelector("table");
    expect(table?.style.textAlign).toBe("center");
    expect(table?.style.minWidth).not.toBe("");
  });

  it("EDT-FR-GUQY: a break with no source writes its level alone", () => {
    const ed = mountRichEditor("");
    const node = ed.schema.nodes.verticalBreak.create({ level: 1, raw: null });
    const out = clipboardDOMSerializer(ed.schema).serializeFragment(node.type.schema.nodes.doc.create(null, [node]).content);
    const spacer = (out as DocumentFragment).querySelector("[data-md-break]");
    expect(spacer?.getAttribute("data-level")).toBe("1");
    expect(spacer?.hasAttribute("data-raw")).toBe(false);
  });

  it("EDT-FR-ZFCW: the flavour carries no attribute that makes content editable", () => {
    const ed = mountRichEditor("Text <!-- note --> end\n\n<!-- %% -->\n\n<!-- block -->\n\nAfter", false);
    selectAll(ed);
    const value = copy(ed)["text/html"];
    expect(value).not.toMatch(/contenteditable/i);
    expect(value).not.toMatch(/class="md-|role=|aria-/);
  });

  it("EDT-FR-GUQY: breaks and comment chips show no text and carry their source", () => {
    const ed = mountRichEditor("Text <!-- note --> end\n\n<!-- %%% -->\n\n<!-- block note -->\n\nAfter");
    selectAll(ed);
    const dom = html(copy(ed)["text/html"]);
    const inline = dom.querySelector("[data-md-comment-inline]");
    const block = dom.querySelector("[data-md-comment]");
    const spacer = dom.querySelector("[data-md-break]");
    expect(inline?.textContent).toBe("");
    expect(inline?.getAttribute("data-raw")).toBe("<!-- note -->");
    expect(block?.textContent).toBe("");
    expect(block?.getAttribute("data-raw")).toBe("<!-- block note -->");
    expect(spacer?.textContent).toBe("");
    expect(spacer?.getAttribute("data-level")).toBe("3");
    expect(spacer?.getAttribute("data-raw")).toBe("<!-- %%% -->");
    expect(dom.textContent).toBe("Text  endAfter");
  });

  it("EDT-FR-GUQY, EDT-FR-XTBS: a paste of the copy writes breaks, comments and alignment back with their bytes", () => {
    const source =
      "<!--   center -->\nCentered\n\n<!--%%-->\nText <!--  note  --> end\n\n<!-- block\nnote -->\n\nAfter";
    const ed = mountRichEditor(source);
    selectAll(ed);
    const flavours = copy(ed);
    const target = mountRichEditor("");
    paste(target, { "text/html": flavours["text/html"] });
    expect(getMarkdown(target)).toBe(source);
  });
});

describe("the clipboard event", () => {
  it("EDT-FR-PAZL: a copy with an empty selection writes nothing", () => {
    const ed = mountRichEditor("Some text");
    ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, 2)));
    const { data, prevented } = clipboardEvent(ed, "copy");
    expect(data).toEqual({});
    expect(prevented).toBe(false);
  });

  it("EDT-FR-PAZL: a cut writes both flavours and removes the selection", () => {
    const ed = mountRichEditor("Keep **cut me** keep");
    selectText(ed, "cut", "me");
    const { data, prevented } = clipboardEvent(ed, "cut");
    expect(prevented).toBe(true);
    expect(data["text/plain"]).toBe("**cut me**");
    expect(html(data["text/html"]).querySelector("strong")?.textContent).toBe("cut me");
    expect(getMarkdown(ed)).toBe("Keep  keep");
  });

  it("EDT-FR-PAZL: a surface that accepts no input copies both flavours", () => {
    const ed = mountRichEditor("Read **only**", false);
    selectAll(ed);
    const data = copy(ed);
    expect(data["text/plain"]).toBe("Read **only**");
    expect(html(data["text/html"]).querySelector("strong")?.textContent).toBe("only");
  });

  it("EDT-FR-PAZL: a cut from a surface that accepts no input removes nothing", () => {
    const ed = mountRichEditor("Read **only**", false);
    selectAll(ed);
    const { data, prevented } = clipboardEvent(ed, "cut");
    expect(prevented).toBe(false);
    expect(data).toEqual({});
    expect(getMarkdown(ed)).toBe("Read **only**");
  });

  it("EDT-FR-XTBS: a paste reads the rich-text flavour where the clipboard has one", () => {
    const ed = mountRichEditor("");
    paste(ed, { "text/html": "<p><strong>rich</strong></p>", "text/plain": "plain" });
    expect(getMarkdown(ed)).toBe("**rich**");
  });

  it("EDT-FR-XTBS: a plain-text paste of Markdown keeps the paste rules of the surface", () => {
    const ed = mountRichEditor("");
    paste(ed, { "text/plain": "**x** and *y*" });
    expect(getMarkdown(ed)).toBe("**x** and *y*");
  });

  it("EDT-FR-XTBS: a paste with plain text alone reads the plain text", () => {
    const ed = mountRichEditor("");
    paste(ed, { "text/plain": "plain words" });
    expect(getMarkdown(ed)).toBe("plain words");
  });
});

describe("the surfaces", () => {
  it("EDT-FR-PAZL: every rich surface gets the clipboard flavours from the shared extension set", () => {
    expect(markdownExtensions().map((extension) => extension.name)).toContain("richClipboard");
  });

  it("EDT-FR-VPQG: words inside a quote or a table cell copy with no quote marker or pipe", () => {
    const ed = mountRichEditor("> quoted words here\n\n| a | b |\n| --- | --- |\n| cell text | 2 |");
    selectText(ed, "words", "here");
    expect(copy(ed)["text/plain"]).toBe("words here");
    selectText(ed, "cell", "text");
    expect(copy(ed)["text/plain"]).toBe("cell text");
  });
});
