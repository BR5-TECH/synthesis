/**
 * The language of a fenced code block of the issue view, and the Gherkin
 * grammar (`MIV-map-issue-view.md` MIV-FR-ALPJ, MIV-FR-IVGV, MIV-FR-EDFS;
 * `ESH-editor-source-files.md` ESH-FR-LMNI, ESH-FR-QBZJ).
 */
import hljs from "highlight.js/lib/common";
import { describe, expect, it, vi } from "vitest";

vi.mock("../logging", () => ({ logWarn: vi.fn(), logInfo: vi.fn(), logDebug: vi.fn(), logError: vi.fn() }));

import { detectLanguage, fenceLanguage, highlightFile, tokenize } from "./syntaxHighlight";

describe("fenceLanguage (MIV-FR-ALPJ, MIV-FR-IVGV)", () => {
  it.each([
    ["Python", "python"],
    ["{.python}", "python"],
    [".rust", "rust"],
    ["language-ts", "ts"],
    ["LANGUAGE-Python", "python"],
    ["py title=x", "py"],
    ["rust,ignore", "rust"],
    ["gherkin", "gherkin"],
    ["feature", "feature"],
    ["sc", "scala"],
    ["unknownlang", null],
    ["", null],
    ["   ", null],
    ["language-", null],
    ["mermaid", null],
    ["calm", null],
  ])("MIV-FR-ALPJ: the info string %j resolves to %j", (info, expected) => {
    expect(fenceLanguage(info)).toBe(expected);
  });

  it("MIV-FR-IVGV: no info string resolves to nothing, and nothing is autodetected", () => {
    const auto = vi.spyOn(hljs, "highlightAuto");
    expect(fenceLanguage(undefined)).toBeNull();
    expect(fenceLanguage(null)).toBeNull();
    expect(fenceLanguage("prose")).toBeNull();
    expect(auto).not.toHaveBeenCalled();
    auto.mockRestore();
  });
});

describe("the Gherkin grammar (ESH-FR-LMNI, MIV-FR-EDFS)", () => {
  it("ESH-FR-LMNI: Gherkin is registered with the aliases gherkin and feature, and takes no part in autodetection", () => {
    expect(hljs.getLanguage("gherkin")).toBeDefined();
    expect(hljs.getLanguage("feature")).toBe(hljs.getLanguage("gherkin"));
    expect(hljs.getLanguage("gherkin")?.disableAutodetect).toBe(true);
  });

  it("ESH-FR-QBZJ: a prose file of Given, When, and Then lines is never detected as Gherkin", () => {
    const prose = [
      "Feature: release notes",
      "Given the team agrees, we ship on Friday.",
      "When the build is green, the release goes out.",
      "Then we write the notes and close the milestone.",
    ].join("\n").repeat(4);
    expect(detectLanguage(prose)).not.toBe("gherkin");
    expect(highlightFile("notes.md", prose)).toBeNull();
  });

  it("MIV-FR-EDFS: the step keywords take the keyword role, and a comment takes the comment role", () => {
    const text = "Scenario: pay\n  # note\n  Given a cart\n  Then it is paid";
    const spans = tokenize(text, "gherkin")!;
    const roleOf = (word: string) => spans.find((s) => text.slice(s.start, s.end).includes(word))?.role;
    expect(roleOf("Given")).toBe("keyword");
    expect(roleOf("Then")).toBe("keyword");
    expect(roleOf("Scenario")).toBe("keyword");
    expect(roleOf("# note")).toBe("comment");
  });
});

describe("Gherkin comments, keywords, and other tokens (EDT-FR-CMLB, EDT-FR-GKWT, EDT-FR-PZRE)", () => {
  /** The spans of `text`, as [text, role] pairs. */
  const spans = (text: string) => (tokenize(text, "gherkin") ?? []).map((s) => [text.slice(s.start, s.end), s.role] as const);
  const roles = (text: string, role: string) => spans(text).filter(([, r]) => r === role).map(([t]) => t);

  it.each(["// note", "  // note", "\t// note", "  # note", "//", "#"])(
    "EDT-FR-CMLB, ESH-FR-LMNI: the line %j is one comment, from its marker to its end",
    (line) => {
      const text = `Feature: x\n${line}\n  Given y`;
      expect(roles(text, "comment")).toEqual([line]);
    },
  );

  it.each([
    "  Given I open http://example.com/a#b",
    "  See http://x // y # z",
    "  | a # b | c // d |",
  ])("EDT-FR-CMLB: a # or // after other text on the line %j does not start a comment", (line) => {
    expect(roles(`Feature: x\n${line}`, "comment")).toEqual([]);
  });

  it("EDT-FR-CMLB, EDT-FR-PZRE: the cells of a table that hold # and // keep the string role", () => {
    expect(roles("Examples:\n  | a # b | c // d |", "string")).toEqual([" a # b ", " c // d "]);
  });

  it("EDT-FR-CMLB, EDT-FR-GKWT: a comment line that holds a keyword is a comment alone", () => {
    const text = "# Given a cart\n// Scenario: x";
    expect(roles(text, "comment")).toEqual(["# Given a cart", "// Scenario: x"]);
    expect(roles(text, "keyword")).toEqual([]);
  });

  it("EDT-FR-GKWT: each structure keyword is one keyword token that ends before its colon", () => {
    const words = ["Scenario Outline", "Scenario Template", "Examples", "Scenarios", "Example", "Rule", "Background", "Business Need", "Ability"];
    const text = words.map((w) => `${w}: x`).join("\n");
    expect(roles(text, "keyword")).toEqual(words);
    expect(roles(text, "punctuation")).toEqual(words.map(() => ":"));
  });

  it.each([
    "If the user pays",
    "Andrew pays",
    "given a cart",
    "feature: x",
    "Feature : x",
    "*foo",
    "the end *",
  ])("EDT-FR-GKWT: the line %j holds no keyword", (line) => {
    expect(roles(line, "keyword")).toEqual([]);
  });

  it("EDT-FR-GKWT: only the keyword at the head of a step line is a keyword, and * followed by a space is a step", () => {
    expect(roles("  When Given is used", "keyword")).toEqual(["When"]);
    expect(roles("  * a step", "keyword")).toEqual(["*"]);
  });

  it("EDT-FR-PZRE: tags, quoted strings, placeholders, and table cells keep their roles", () => {
    const text = '@smoke @wip\nScenario Outline: pay <n>\n  Given "quoted" and <name>\n  Examples:\n    | <name> | b |';
    expect(roles(text, "meta")).toEqual(["@smoke @wip"]);
    expect(roles(text, "string")).toContain('"quoted"');
    expect(roles(text, "string")).toContain(" b ");
    expect(roles(text, "variable")).toEqual(["<n>", "<name>", "<name>"]);
  });

  it("EDT-FR-PZRE: a doc string is all string, with no keyword or comment inside it; the step after it is a keyword again", () => {
    const doc = '    """\n    Given x\n    # not\n    // not\n    Scenario: y\n    """';
    const text = `  Then it reads:\n${doc}\n  Then done`;
    expect(roles(text, "string")).toEqual([doc]);
    expect(roles(text, "comment")).toEqual([]);
    expect(roles(text, "keyword")).toEqual(["Then", "Then"]);
  });

  it("EDT-FR-PZRE: a doc string with a content type, and an unclosed doc string, are each one string", () => {
    expect(roles('"""markdown\n# Title\n"""', "string")).toEqual(['"""markdown\n# Title\n"""']);
    expect(roles('"""\nGiven x', "string")).toEqual(['"""\nGiven x']);
  });

  it("ESH-FR-QBZJ: prose with // lines is never detected as Gherkin", () => {
    const prose = ["// release notes", "Given the team agrees, we ship on Friday.", "When the build is green, the release goes out."].join("\n").repeat(4);
    expect(detectLanguage(prose)).not.toBe("gherkin");
    expect(highlightFile("notes.md", prose)).toBeNull();
  });
});
