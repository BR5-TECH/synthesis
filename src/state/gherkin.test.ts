/**
 * `EDT-editor.md` EDT-FR-QHVR, EDT-FR-GKWT, EDT-FR-CMLB: what makes a fence a
 * Gherkin fence, and the class names of its tokens.
 */
import { describe, expect, it } from "vitest";


import { gherkinKeywordKind, gherkinTokenClass, isGherkinFence } from "./gherkin";

describe("isGherkinFence (EDT-FR-QHVR)", () => {
  it.each(["gherkin", "feature", "Gherkin", "FEATURE", " gherkin ", "gherkin title=x", "language-gherkin", "{.feature}"])(
    "EDT-FR-QHVR: the info string %j names Gherkin",
    (info) => expect(isGherkinFence(info)).toBe(true),
  );

  it.each([["cucumber"], ["ts"], ["mermaid"], [""], [null], [undefined], [42]])(
    "EDT-FR-QHVR: the info string %j does not name Gherkin",
    (info) => expect(isGherkinFence(info)).toBe(false),
  );
});

describe("gherkinKeywordKind (EDT-FR-GKWT)", () => {
  it.each([
    "Feature",
    "Rule",
    "Background",
    "Scenario",
    "Example",
    "Scenario Outline",
    "Scenario Template",
    "Examples",
    "Scenarios",
    "Business Need",
    "Ability",
  ])("EDT-FR-GKWT: %s is a structure keyword", (word) => {
    expect(gherkinKeywordKind("keyword", word)).toBe("structure");
  });

  it.each(["Given", "When", "Then", "And", "But", "*"])("EDT-FR-GKWT: %s is a step keyword", (word) => {
    expect(gherkinKeywordKind("keyword", word)).toBe("step");
  });

  it.each(["If", "given", "Outline", "Business", "Need"])("EDT-FR-GKWT: %s is no keyword", (word) => {
    expect(gherkinKeywordKind("keyword", word)).toBeNull();
  });

  it("EDT-FR-GKWT: a token without the keyword role is no keyword, whatever its text", () => {
    expect(gherkinKeywordKind("string", "Given")).toBeNull();
    expect(gherkinKeywordKind("meta", "Feature")).toBeNull();
  });
});

describe("gherkinTokenClass (EDT-FR-GKWT, EDT-FR-CMLB)", () => {
  it("EDT-FR-GKWT, EDT-FR-CMLB: keywords and comments carry their Gherkin treatment; other roles keep their role alone", () => {
    expect(gherkinTokenClass("comment", "  // note")).toBe("hl hl--comment hl--gherkin-comment");
    expect(gherkinTokenClass("keyword", "Feature")).toBe("hl hl--keyword hl--gherkin-structure");
    expect(gherkinTokenClass("keyword", "*")).toBe("hl hl--keyword hl--gherkin-step");
    expect(gherkinTokenClass("keyword", "Unknown")).toBe("hl hl--keyword");
    expect(gherkinTokenClass("string", '"x"')).toBe("hl hl--string");
  });
});
