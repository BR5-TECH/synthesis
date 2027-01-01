// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/react";

import { getMarkdown, markdownExtensions } from "../markdownFidelity";
import { resetLogBufferForTest } from "../../logging";
import * as logging from "../../logging";
import { DEFAULT_MARGINS, pageGeometry, textHeight } from "./geometry";
import type { MeasuredBlock } from "./measure";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve()) }));

/** jsdom lays nothing out, so the test gives the measured blocks. */
let measured: () => MeasuredBlock[] = () => [];
vi.mock("./measure", () => ({ measureBlocks: () => measured() }));

import { PageView, pageViewKey, setPageGeometry } from "./plugin";

const PAGE = pageGeometry(DEFAULT_MARGINS, 1);
const BODY = "First paragraph.\n\nSecond paragraph.";

function block(over: Partial<MeasuredBlock>): MeasuredBlock {
  return {
    kind: "solid",
    top: 0,
    bottom: 0,
    lead: 0,
    before: 0,
    columns: 0,
    left: () => 40,
    lineStart: () => 0,
    ...over,
  };
}

let editor: Editor;
beforeEach(() => {
  resetLogBufferForTest();
  const host = document.createElement("div");
  document.body.appendChild(host);
  editor = new Editor({ element: host, extensions: markdownExtensions([PageView]), content: BODY });
  const second = editor.state.doc.child(0).nodeSize;
  measured = () => [
    block({ bottom: 20 }),
    block({ top: 30, bottom: 30 + textHeight(PAGE), before: second }),
  ];
});
afterEach(() => {
  editor.destroy();
  document.body.replaceChildren();
  vi.restoreAllMocks();
});

const gaps = () => [...document.querySelectorAll<HTMLElement>(".pv-gap")];
const numbers = () =>
  [...document.querySelectorAll<HTMLElement>("[data-page]")].map((el) => el.dataset.page);

describe("the page view plugin", () => {
  it("PGV-FR-HVRC, PGV-FR-NOMS: a gap moves the next block to the next page, with the numbers", () => {
    setPageGeometry(editor.view, PAGE);
    expect(gaps()).toHaveLength(1);
    // The block was at 30, and the text of page 2 starts one page further.
    expect(parseFloat(gaps()[0].style.height)).toBeCloseTo(PAGE.height + PAGE.band - 30, 1);
    expect(gaps()[0].nextElementSibling).toHaveTextContent("Second paragraph.");
    expect(numbers()).toEqual(["1 of 2", "2 of 2"]);
    expect(editor.view.dom.textContent).not.toContain("of 2");
  });

  it("PGV-FR-VHEG: the pages change neither the document nor the selection", () => {
    const updates = vi.fn();
    editor.on("update", updates);
    editor.commands.setTextSelection(5);
    const before = editor.state;
    setPageGeometry(editor.view, PAGE);
    setPageGeometry(editor.view, null);
    expect(gaps()).toHaveLength(0);
    expect(editor.state.doc).toBe(before.doc);
    expect(editor.state.selection.eq(before.selection)).toBe(true);
    expect(getMarkdown(editor)).toBe(BODY);
    expect(updates).not.toHaveBeenCalled();
  });

  it("PGV-FR-GAHP: the pages follow an edit", async () => {
    setPageGeometry(editor.view, PAGE);
    measured = () => [block({ bottom: 20 }), block({ top: 30, bottom: 50 })];
    editor.commands.insertContentAt(1, "More ");
    await vi.waitFor(() => expect(numbers()).toEqual(["1 of 1"]));
    expect(gaps()).toHaveLength(0);
  });

  it("PGV-FR-LGZW: a gap between two rows is a row of the same table", () => {
    editor.commands.setContent("| A | B |\n| --- | --- |\n| 1 | 2 |");
    const row = 1 + editor.state.doc.child(0).child(0).nodeSize;
    measured = () => [
      block({ bottom: 20 }),
      block({ top: 20, bottom: 20 + textHeight(PAGE), before: row, columns: 2 }),
    ];
    setPageGeometry(editor.view, PAGE);
    expect(gaps()[0].tagName).toBe("TR");
    expect(gaps()[0].parentElement?.tagName).toBe("TBODY");
    expect(gaps()[0].querySelector("td")?.colSpan).toBe(2);
  });

  it("PGV-FR-PNKA: a layout that fails shows the text with no page breaks", () => {
    const warn = vi.spyOn(logging, "logWarn");
    setPageGeometry(editor.view, PAGE);
    measured = () => {
      throw new Error("no layout");
    };
    setPageGeometry(editor.view, pageGeometry(DEFAULT_MARGINS, 2));
    expect(gaps()).toHaveLength(0);
    expect(pageViewKey.getState(editor.state)?.page).not.toBeNull();
    expect(editor.view.dom).toHaveTextContent("Second paragraph.");
    expect(editor.isEditable).toBe(true);
    expect(warn).toHaveBeenCalledTimes(1);
  });
});
