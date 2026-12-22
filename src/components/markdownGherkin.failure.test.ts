// @vitest-environment jsdom
/**
 * `EDT-editor.md` EDT-FR-QHVR: a Gherkin fence that cannot be tokenised shows
 * plain, and each surface reports it once.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/react";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);
vi.mock("../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
}));
vi.mock("../state/syntaxHighlight", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../state/syntaxHighlight")>()),
  tokenize: vi.fn(() => null),
}));

import { logDebug } from "../logging";
import { markdownExtensions } from "./markdownFidelity";

const NOT_TOKENISED = "gherkin fence not tokenised; shown plain";
/** The Gherkin reports alone, so a record of another extension cannot count. */
const reports = () => vi.mocked(logDebug).mock.calls.filter((call) => call[1] === NOT_TOKENISED);

let editors: Editor[] = [];

function mount(content: string): Editor {
  const ed = new Editor({ extensions: markdownExtensions(), content });
  editors.push(ed);
  return ed;
}

afterEach(() => {
  for (const ed of editors) ed.destroy();
  editors = [];
  vi.mocked(logDebug).mockClear();
});

describe("a Gherkin fence that cannot be tokenised (EDT-FR-QHVR)", () => {
  it("EDT-FR-QHVR: the fence shows plain, and each surface reports it once", () => {
    const ed = mount("```gherkin\nGiven a\n```\n\nAfter.");
    const pre = ed.view.dom.querySelector("pre")!;
    expect(pre.getAttribute("data-highlight")).toBe("gherkin");
    expect(pre.querySelector(".hl")).toBeNull();
    expect(pre.textContent).toBe("Given a");

    // Two edits inside the fence: each one tokenises the changed fence again.
    ed.view.dispatch(ed.state.tr.insertText("b", 8));
    ed.view.dispatch(ed.state.tr.insertText("c", 9));
    expect(ed.view.dom.querySelector("pre")!.textContent).toBe("Given abc");
    expect(reports()).toEqual([[["frontend"], NOT_TOKENISED, {}]]);

    mount("```gherkin\nWhen x\n```");
    expect(reports()).toHaveLength(2);
  });
});
