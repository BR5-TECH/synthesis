// @vitest-environment jsdom
/**
 * `EDT-editor.md` EDT-FR-QHVR – EDT-FR-NXUD: Gherkin highlighting on a rich
 * surface, at the level of the ProseMirror view.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor, Extension } from "@tiptap/react";
import { TextSelection } from "@tiptap/pm/state";
import { history, redo, undo, undoDepth } from "@tiptap/pm/history";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);
vi.mock("../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
}));

import { logDebug } from "../logging";
import { resetMermaidMock } from "../test/mermaidMock";
import { resetMermaidForTest } from "./markdownMermaidRender";
import { getMarkdown, markdownExtensions } from "./markdownFidelity";
import { gherkinHighlightKey } from "./markdownGherkin";

/** An undo history, as a surface that edits the document carries one. */
const History = Extension.create({
  name: "testHistory",
  addProseMirrorPlugins() {
    return [history()];
  },
});

const SCENARIO = [
  "@checkout",
  "Feature: Checkout",
  "  # hash comment",
  "  // slash comment",
  "  Background:",
  '    Given a cart with "two" items',
  "  Scenario Outline: Pay <amount>",
  "    When Ada pays",
  "    Then the order is placed",
  "    And a receipt is sent",
  "    But no card form is shown",
  "    * the link is https://shop.example/#top",
  "    Examples:",
  "      | amount |",
  "      | 10     |",
].join("\n");

const fenceOf = (info: string, body = SCENARIO) => "```" + info + "\n" + body + "\n```";

let editors: Editor[] = [];

function mount(content: string, editable = true, extra = false): Editor {
  const extensions = extra ? markdownExtensions([History]) : markdownExtensions();
  const ed = new Editor({ extensions, content, editable });
  editors.push(ed);
  return ed;
}

const NOT_TOKENISED = "gherkin fence not tokenised; shown plain";

beforeEach(() => {
  // A Mermaid fence of one test must not log into the next one.
  resetMermaidForTest();
  resetMermaidMock();
});

afterEach(() => {
  for (const ed of editors) ed.destroy();
  editors = [];
  vi.mocked(logDebug).mockClear();
});

const pres = (ed: Editor) => Array.from(ed.view.dom.querySelectorAll("pre"));
const textsOf = (root: Element, selector: string) =>
  Array.from(root.querySelectorAll(selector)).map((el) => el.textContent);

/** The position right after the first match of `needle` in the doc text. */
function posAfter(ed: Editor, needle: string): number {
  let found = -1;
  ed.state.doc.descendants((node, pos) => {
    if (found >= 0) return false;
    if (node.isText && node.text?.includes(needle)) found = pos + node.text.indexOf(needle) + needle.length;
    return true;
  });
  if (found < 0) throw new Error(`no ${needle}`);
  return found;
}

function insertAt(ed: Editor, pos: number, text: string) {
  ed.view.dispatch(ed.state.tr.insertText(text, pos));
}

describe("a Gherkin fence on a rich surface (EDT-FR-QHVR, EDT-FR-GKWT, EDT-FR-CMLB, EDT-FR-PZRE)", () => {
  it("EDT-FR-QHVR, EDT-FR-GKWT, EDT-FR-CMLB, EDT-FR-PZRE: each token takes its treatment, and the text stays the source", () => {
    const ed = mount(fenceOf("gherkin"));
    const pre = pres(ed)[0];
    expect(pre.getAttribute("data-highlight")).toBe("gherkin");
    expect(pre.textContent).toBe(SCENARIO);
    expect(textsOf(pre, ".hl--gherkin-structure")).toEqual(["Feature", "Background", "Scenario Outline", "Examples"]);
    expect(textsOf(pre, ".hl--gherkin-step")).toEqual(["Given", "When", "Then", "And", "But", "*"]);
    expect(textsOf(pre, ".hl--gherkin-comment")).toEqual(["  # hash comment", "  // slash comment"]);
    expect(textsOf(pre, ".hl--meta")).toEqual(["@checkout"]);
    expect(textsOf(pre, ".hl--string")).toContain('"two"');
    expect(textsOf(pre, ".hl--variable")).toEqual(["<amount>"]);
    expect(textsOf(pre, ".hl--string")).toEqual(expect.arrayContaining([" amount ", " 10     "]));
  });

  it("EDT-FR-GKWT, EDT-FR-PZRE: Rule and Business Need are structure keywords, and a # line in a doc string is no comment", () => {
    const body = 'Business Need: pay\n  Rule: r\n  Scenario: s\n    Then it reads:\n      """\n      # inside\n      """';
    const pre = pres(mount(fenceOf("gherkin", body)))[0];
    expect(textsOf(pre, ".hl--gherkin-structure")).toEqual(["Business Need", "Rule", "Scenario"]);
    expect(textsOf(pre, ".hl--gherkin-comment")).toEqual([]);
    expect(textsOf(pre, ".hl--string").join("")).toContain("# inside");
  });

  it.each(["feature", "Gherkin", "FEATURE", "GHERKIN"])("EDT-FR-QHVR: a %s fence is highlighted", (info) => {
    const ed = mount(fenceOf(info));
    expect(pres(ed)[0].getAttribute("data-highlight")).toBe("gherkin");
    expect(textsOf(pres(ed)[0], ".hl--gherkin-step")).toContain("Given");
  });

  it("EDT-FR-QHVR: fences in other languages, and a diagram fence, get no Gherkin highlighting", async () => {
    const doc = [
      fenceOf("ts", "// note\nconst a = 1;"),
      "```\nGiven a cart\n```",
      fenceOf("cucumber"),
      fenceOf("text"),
      "```mermaid\ngraph TD\nA-->B\n```",
    ].join("\n\n");
    const ed = mount(doc);
    const all = pres(ed);
    expect(all).toHaveLength(5);
    for (const pre of all) {
      expect(pre.getAttribute("data-highlight")).toBeNull();
      expect(pre.querySelector(".hl")).toBeNull();
    }
    expect(all[4].getAttribute("data-diagram-view")).not.toBeNull();
    // Let the diagram render end inside this test.
    await vi.waitFor(() => expect(all[4].getAttribute("data-diagram-view")).toBe("diagram"));
  });

  it("EDT-FR-QHVR: an inert surface highlights the fence the same way", () => {
    const ed = mount(fenceOf("gherkin"), false);
    const pre = pres(ed)[0];
    expect(pre.getAttribute("data-highlight")).toBe("gherkin");
    expect(textsOf(pre, ".hl--gherkin-structure")).toEqual(["Feature", "Background", "Scenario Outline", "Examples"]);
    expect(textsOf(pre, ".hl--gherkin-comment")).toHaveLength(2);
  });

  it("EDT-FR-QHVR: a Gherkin fence inside a quote and inside a list item is highlighted", () => {
    const ed = mount("> ```gherkin\n> Given a\n> ```\n\n- item\n\n  ```gherkin\n  When b\n  ```");
    expect(textsOf(ed.view.dom, ".hl--gherkin-step")).toEqual(["Given", "When"]);
  });

  it("EDT-FR-QHVR: an empty fence is marked as Gherkin, has no token, and reports nothing", () => {
    const ed = mount("```gherkin\n```");
    expect(pres(ed)[0].getAttribute("data-highlight")).toBe("gherkin");
    expect(pres(ed)[0].querySelector(".hl")).toBeNull();
    expect(logDebug).not.toHaveBeenCalledWith(expect.anything(), NOT_TOKENISED, expect.anything());
  });
});

describe("Gherkin highlighting is view state (EDT-FR-NXUD)", () => {
  it("EDT-FR-NXUD: the serialisation is the input, byte for byte", () => {
    for (const doc of [
      fenceOf("gherkin"),
      fenceOf("feature", "Feature: x\n  // a\n  # b\n  Given c"),
    ]) {
      const ed = mount(doc);
      expect(getMarkdown(ed)).toBe(doc);
    }
  });

  it("EDT-FR-NXUD: a mount adds no undo step, and an edit adds exactly one", () => {
    const ed = mount(fenceOf("gherkin") + "\n\nAfter.", true, true);
    expect(undoDepth(ed.state)).toBe(0);
    insertAt(ed, posAfter(ed, "When Ada pays"), " now");
    expect(undoDepth(ed.state)).toBe(1);
  });

  it("EDT-FR-NXUD: a selection change keeps the same decoration set", () => {
    const ed = mount(fenceOf("gherkin") + "\n\nAfter.");
    const before = gherkinHighlightKey.getState(ed.state);
    ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, 3)));
    expect(gherkinHighlightKey.getState(ed.state)).toBe(before);
  });

  it("EDT-FR-NXUD: the highlighting follows an edit, an undo, and a redo", () => {
    const ed = mount(fenceOf("gherkin", "Scenario: x\n  Then a"), true, true);
    const pre = () => pres(ed)[0];

    insertAt(ed, posAfter(ed, "Then a"), "\n  When b");
    expect(textsOf(pre(), ".hl--gherkin-step")).toEqual(["Then", "When"]);

    insertAt(ed, posAfter(ed, "Scenario: x\n  "), "# ");
    expect(textsOf(pre(), ".hl--gherkin-comment")).toEqual(["  # Then a"]);
    expect(textsOf(pre(), ".hl--gherkin-step")).toEqual(["When"]);

    undo(ed.state, ed.view.dispatch);
    expect(textsOf(pre(), ".hl--gherkin-comment")).toEqual([]);
    expect(textsOf(pre(), ".hl--gherkin-step")).toEqual(["Then", "When"]);

    redo(ed.state, ed.view.dispatch);
    expect(textsOf(pre(), ".hl--gherkin-comment")).toEqual(["  # Then a"]);
  });

  it("EDT-FR-NXUD: an edit above the fence moves no token off its text", () => {
    const ed = mount("Intro.\n\n" + fenceOf("gherkin"));
    insertAt(ed, 1, "A longer intro. ");
    const pre = pres(ed)[0];
    expect(textsOf(pre, ".hl--gherkin-structure")).toEqual(["Feature", "Background", "Scenario Outline", "Examples"]);
    expect(textsOf(pre, ".hl--gherkin-step")).toEqual(["Given", "When", "Then", "And", "But", "*"]);
  });

  it("EDT-FR-NXUD: an edit in one fence leaves the tokens of another fence correct", () => {
    const ed = mount(fenceOf("gherkin", "Scenario: a\n  Given x") + "\n\n" + fenceOf("gherkin", "Scenario: b\n  Then y"));
    insertAt(ed, posAfter(ed, "Given x"), "\n  And z");
    const [first, second] = pres(ed);
    expect(textsOf(first, ".hl--gherkin-step")).toEqual(["Given", "And"]);
    expect(textsOf(second, ".hl--gherkin-step")).toEqual(["Then"]);
    expect(textsOf(second, ".hl--gherkin-structure")).toEqual(["Scenario"]);
  });

  it("EDT-FR-QHVR: a change of the fence language adds or removes the highlighting", () => {
    const ed = mount(fenceOf("gherkin", "Given x"));
    const setLanguage = (language: string) => {
      ed.view.dispatch(ed.state.tr.setNodeMarkup(0, undefined, { language }));
    };
    setLanguage("text");
    expect(pres(ed)[0].getAttribute("data-highlight")).toBeNull();
    expect(pres(ed)[0].querySelector(".hl")).toBeNull();
    setLanguage("gherkin");
    expect(pres(ed)[0].getAttribute("data-highlight")).toBe("gherkin");
    expect(textsOf(pres(ed)[0], ".hl--gherkin-step")).toEqual(["Given"]);
  });
});
