// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/react";

import { markdownExtensions } from "../markdownFidelity";
import { DEFAULT_MARGINS, pageGeometry } from "./geometry";
import { PageView, pageViewKey } from "./plugin";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve()) }));

/** Lines of 6 characters. "line-3" starts page 2. */
const CODE = "line-1\nline-2\nline-3\nline-4";
const LINE = 7;
/** The position of the first character of the code. */
const START = 1;
const BREAK = START + 2 * LINE;

let editor: Editor;
beforeEach(() => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  editor = new Editor({
    element: host,
    extensions: markdownExtensions([PageView]),
    content: `\`\`\`\n${CODE}\n\`\`\``,
  });
  const gap = { pos: BREAK, height: 300, band: 100, left: 0, columns: 0, page: 1 };
  const { view } = editor;
  view.dispatch(
    view.state.tr.setMeta(pageViewKey, { type: "page", page: pageGeometry(DEFAULT_MARGINS, 1) }),
  );
  view.dispatch(view.state.tr.setMeta(pageViewKey, { type: "layout", gaps: [gap], pages: 2 }));
  // jsdom lays nothing out: each character is 10 pixels wide, and page 2 is far below.
  vi.spyOn(editor.view, "coordsAtPos").mockImplementation((pos) => {
    const line = Math.floor((pos - START) / LINE);
    const top = line * 20 + (line >= 2 ? 300 : 0);
    const left = ((pos - START) % LINE) * 10;
    return { top, bottom: top + 15, left, right: left };
  });
});
afterEach(() => {
  editor.destroy();
  document.body.replaceChildren();
});

describe("Up and Down across a page break in a code block", () => {
  it.each([
    ["Up goes to the last line of the page before", BREAK + 3, "ArrowUp", {}, [BREAK - LINE + 3, BREAK - LINE + 3]],
    ["Down goes to the first line of the next page", BREAK - LINE + 4, "ArrowDown", {}, [BREAK + 4, BREAK + 4]],
    ["Shift keeps the start of the selection", BREAK + 3, "ArrowUp", { shiftKey: true }, [BREAK + 3, BREAK - LINE + 3]],
    ["a line that is not at the break is left to the browser", BREAK + LINE + 3, "ArrowUp", {}, null],
    ["a modifier is left to the browser", BREAK + 3, "ArrowUp", { metaKey: true }, null],
    ["another key is left to the browser", BREAK + 3, "ArrowLeft", {}, null],
  ] as const)("PGV-FR-YKUE: %s", (_name, caret, key, modifiers, expected) => {
    editor.commands.setTextSelection(caret);
    const event = new KeyboardEvent("keydown", { key, ...modifiers });
    const plugin = pageViewKey.get(editor.state)!;
    const moved = plugin.props.handleKeyDown!.call(plugin, editor.view, event);
    expect(moved).toBe(expected !== null);
    const { anchor, head } = editor.state.selection;
    expect([anchor, head]).toEqual(expected ?? [caret, caret]);
  });
});
