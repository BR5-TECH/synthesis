// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/react";

import { getMarkdown, markdownExtensions } from "../markdownFidelity";
import { resetLogBufferForTest } from "../../logging";
import * as logging from "../../logging";
import { DIAGRAM_LAYOUT_EVENT } from "../markdownMermaid";
import { DEFAULT_MARGINS, pageGeometry, textHeight } from "./geometry";
import type { MeasuredBlock } from "./measure";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve()) }));

/** jsdom lays nothing out, so the test gives the measured blocks. */
let measured: () => MeasuredBlock[] = () => [];
vi.mock("./measure", () => ({ measureBlocks: () => measured() }));

import { PageView, pageViewKey, setPageGeometry } from "./plugin";

const PAGE = pageGeometry(DEFAULT_MARGINS, 1);
const BODY = "First paragraph.\n\nSecond paragraph.\n\nThird paragraph.";
/** The distance from the top of a page to the top of the next one. */
const PITCH = PAGE.height + PAGE.band;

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
    block({
      top: 60 + textHeight(PAGE),
      bottom: 80 + textHeight(PAGE),
      before: second + editor.state.doc.child(1).nodeSize,
    }),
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
  it("PGV-FR-HVRC, PGV-FR-NOMS, PGV-FR-IQWV: each gap moves its block to the next page, with the numbers", () => {
    setPageGeometry(editor.view, PAGE);
    expect(gaps().map((gap) => gap.nextElementSibling?.textContent)).toEqual([
      "Second paragraph.",
      "Third paragraph.",
    ]);
    const [first, second] = gaps().map((gap) => parseFloat(gap.style.height));
    // Block 2 was at 30, and the text of page 2 starts one page further.
    expect(first).toBeCloseTo(PITCH - 30, 1);
    // Block 3 was 30 below a block as tall as the text of a page.
    expect(second).toBeCloseTo(PITCH - 30 - textHeight(PAGE), 1);
    // The band of field stands below the bottom margin of the page that ends.
    const band = gaps()[1].querySelector<HTMLElement>(".pv-gap__page")!;
    expect(parseFloat(band.style.getPropertyValue("--pv-gap-band"))).toBeCloseTo(
      second - PAGE.top - PAGE.band,
      1,
    );
    expect(numbers()).toEqual(["1 of 3", "2 of 3", "3 of 3"]);
    expect(editor.view.dom.textContent).not.toContain("of 3");
    const total = editor.view.dom.parentElement!.style.getPropertyValue("--pv-total");
    expect(parseFloat(total)).toBeCloseTo(3 * PITCH - PAGE.band, 1);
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

  const shrink = () => {
    measured = () => [block({ bottom: 20 }), block({ top: 30, bottom: 50 })];
  };

  it.each<[string, () => void]>([
    ["an edit", () => editor.commands.insertContentAt(1, "More ")],
    ["a diagram", () => editor.view.dom.dispatchEvent(new CustomEvent(DIAGRAM_LAYOUT_EVENT))],
    // `load` does not bubble.
    ["a picture that loads", () => editor.view.dom.firstElementChild!.dispatchEvent(new Event("load"))],
  ])("PGV-FR-GAHP: the pages follow %s", async (_name, trigger) => {
    setPageGeometry(editor.view, PAGE);
    shrink();
    trigger();
    await vi.waitFor(() => expect(numbers()).toEqual(["1 of 1"]));
    expect(gaps()).toHaveLength(0);
  });

  it("PGV-FR-GAHP: the pages wait for the end of a composition", async () => {
    setPageGeometry(editor.view, PAGE);
    shrink();
    const composing = vi.spyOn(editor.view, "composing", "get").mockReturnValue(true);
    editor.commands.insertContentAt(1, "More ");
    // The layout of the edit was asked for first, so it runs before this frame.
    await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(numbers()).toHaveLength(3);
    composing.mockReturnValue(false);
    editor.view.dom.dispatchEvent(new Event("compositionend"));
    await vi.waitFor(() => expect(numbers()).toEqual(["1 of 1"]));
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
