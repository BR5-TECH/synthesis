// @vitest-environment jsdom
/**
 * The HLD parts on the two editing surfaces (`HLE-hld-editor.md`
 * HLE-FR-PNUW): the caret selects the innermost part of the index that holds it.
 */
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { Editor } from "@tiptap/react";

import { resetLogBufferForTest } from "../../../logging";
import type { HldPart } from "../../../types";
import { markdownExtensions } from "../../markdownFidelity";
import { partsAt } from "./hldModel";
import { surfaceRanges, type Surface } from "./hldSurface";

const SOURCE = [
  "# Product",
  "",
  "Loose text.",
  "",
  "## Debugging",
  "",
  "- **Causal debugging.** Above waveforms.",
  "  - TF-6.2 Waveform latency is low.",
  "  - It keeps the order.",
  "- **Rules** <!-- id: FA-7 --> with a hidden ID.",
  "",
  "TF-6.3: The view opens fast.",
  "Its second line.",
  "",
  "| ID | Rule |",
  "|----|------|",
  "| TF-6.4 | A table rule. |",
  "",
  "```",
  "- TF-9.9 Fenced.",
  "```",
  "",
  "### TF-7 Export",
  "",
  "An export is made.",
  "",
  "## Debugging",
  "",
  "A second section.",
].join("\n");

const part = (key: string, over: Partial<HldPart> = {}): HldPart => ({
  key,
  kind: "requirement",
  requirementId: key,
  title: "",
  section: null,
  line: 1,
  level: null,
  textHash: "",
  tickets: [],
  ...over,
});
const section = (key: string, level: number, title = key) =>
  part(key, { kind: "section", requirementId: null, title, level });

/** The parts of the text, as the index lists them. */
const PARTS: HldPart[] = [
  section("Product", 1),
  section("Debugging", 2),
  part("Causal debugging", { kind: "feature", requirementId: null, title: "Causal debugging" }),
  part("TF-6.2"),
  part("FA-7", { title: "Rules" }),
  part("TF-6.3"),
  part("TF-6.4"),
  part("TF-7", { title: "Export", level: 3 }),
  section("Product > Debugging", 2, "Debugging"),
];

const CASES: [string, string | null][] = [
  ["Loose", "Product"],
  ["Above waveforms", "Causal debugging"],
  ["latency", "TF-6.2"],
  ["keeps the order", "Causal debugging"],
  ["hidden ID", "FA-7"],
  ["opens fast", "TF-6.3"],
  ["table rule", "TF-6.4"],
  ["Fenced", "Debugging"],
  ["export is made", "TF-7"],
  ["second section", "Product > Debugging"],
];

let editor: Editor;

beforeAll(() => {
  resetLogBufferForTest();
  const element = document.createElement("div");
  document.body.appendChild(element);
  editor = new Editor({ element, extensions: markdownExtensions(), content: SOURCE });
});
afterAll(() => {
  editor.destroy();
  document.body.innerHTML = "";
});

function richPosition(text: string): number {
  let found = -1;
  editor.state.doc.descendants((node, pos) => {
    if (found < 0 && node.isText && node.text!.includes(text)) found = pos + node.text!.indexOf(text);
  });
  return found;
}

describe.each(["text", "wysiwyg"] as const)("the %s surface", (mode) => {
  const surface = (): Surface => ({ editor, textarea: null, mode, source: SOURCE });

  it.each(CASES)("HLE-FR-PNUW: the caret in `%s` is in %s", (text, key) => {
    const offset = mode === "text" ? SOURCE.indexOf(text) : richPosition(text);
    expect(offset).toBeGreaterThanOrEqual(0);
    expect(partsAt(surfaceRanges(surface(), PARTS), offset)[0]?.key ?? null).toBe(key);
  });
});
