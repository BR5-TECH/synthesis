// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { isImeComposing } from "./imeComposition";

describe("isImeComposing (SNV-FR-PZJJ)", () => {
  it("SNV-FR-PZJJ: reads the flag of a DOM keyboard event", () => {
    const composing = new KeyboardEvent("keydown", { key: "Enter", isComposing: true });
    const plain = new KeyboardEvent("keydown", { key: "Enter" });
    expect(isImeComposing(composing)).toBe(true);
    expect(isImeComposing(plain)).toBe(false);
  });

  it("SNV-FR-PZJJ: reads the flag of a React event on its native event", () => {
    expect(isImeComposing({ nativeEvent: { isComposing: true } })).toBe(true);
    expect(isImeComposing({ nativeEvent: { isComposing: false } })).toBe(false);
  });

  it("SNV-FR-PZJJ: reads key code 229, which WebKit sends with no flag at the end of a composition", () => {
    expect(isImeComposing({ keyCode: 229 })).toBe(true);
    expect(isImeComposing({ nativeEvent: { keyCode: 229 } })).toBe(true);
    expect(isImeComposing({ keyCode: 13 })).toBe(false);
  });
});
