import { describe, expect, it } from "vitest";
import { blocksFor, decl, sheet } from "../../test/cssRules";

/**
 * The requirements of the issue view that live in the stylesheet alone
 * (`MIV-map-issue-view.md`). Vitest applies no CSS, so a component test
 * cannot see any of these.
 */
const css = sheet("kit.css");

function first(selector: string): string {
  const blocks = blocksFor(css, selector);
  expect(blocks.length, `expected a rule for ${selector}`).toBeGreaterThan(0);
  return blocks[0];
}

describe("the issue view stylesheet (MIV)", () => {
  it("MIV-FR-HGGS: the view stands 20px and 24px inside the canvas, with no scrim and no transform that would move a fixed menu", () => {
    const rule = first(".miv-sheet");
    expect(decl(rule, "position")).toBe("absolute");
    expect(decl(rule, "inset")).toBe("var(--sp-5) var(--sp-6)");
    expect(decl(rule, "transform")).toBeNull();
    expect(decl(rule, "background")).toBe("var(--bg-canvas)");
    expect(decl(rule, "border")).toBe("1px solid var(--border-2)");
    expect(decl(rule, "border-radius")).toBe("var(--r-lg)");
    expect(sheet("kit/issue-view.css")).not.toMatch(/::backdrop|scrim-/);
  });

  it("MIV-FR-HGAQ: the dialogs of the canvas open above the view", () => {
    const view = Number(decl(first(".miv-sheet"), "z-index"));
    const dialog = Number(decl(first(".flow-dialog"), "z-index"));
    expect(dialog).toBeGreaterThan(view);
  });

  it("MIV-FR-BYHD, MIV-FR-IIMQ, MIV-FR-RWHK: 296px beside the text, one shared column of 320px, and below the text under 720px", () => {
    expect(decl(first('.miv-body-grid[data-layout="wide"] .miv-side'), "width")).toBe("296px");
    const shared = first('.miv-body-grid[data-layout="stacked"] .miv-sides');
    expect(decl(shared, "width")).toBe("320px");
    expect(decl(shared, "flex-direction")).toBe("column");
    expect(decl(first(".miv-sheet"), "container-type")).toBe("inline-size");
    // The narrow rules stand last, or the base rules of the same weight win and the text has no height.
    const own = sheet("kit/issue-view.css");
    expect(own.lastIndexOf("@container")).toBeGreaterThan(own.lastIndexOf("\n.miv-"));
  });

  it("MIV-FR-DDAF: a fenced code block keeps its whitespace, scrolls in place of a wrap, and labels its language at the trailing edge", () => {
    const pre = first(".doc pre.code-fence");
    expect(decl(pre, "white-space")).toBe("pre");
    expect(decl(pre, "overflow-x")).toBe("auto");
    expect(decl(blocksFor(sheet("colors_and_type.css"), ".doc pre")[0], "background")).toBe("var(--bg-sunken)");
    const label = first(".code-fence__lang");
    expect(decl(label, "position")).toBe("absolute");
    expect(decl(label, "right")).toBe("var(--sp-2)");
  });

  it("MIV layout notes: the header, the measure of the text, the title, and a property row take the sizes of the design", () => {
    expect(decl(first(".miv-head"), "min-height")).toBe("44px");
    expect(decl(first(".miv-main__inner"), "max-width")).toBe("760px");
    expect(decl(first(".miv-main__inner"), "box-sizing")).toBe("border-box");
    expect(decl(first(".miv-title"), "font-size")).toBe("var(--fs-doc-2xl)");
    expect(sheet("kit/issue-view.css")).not.toMatch(/#[0-9a-fA-F]{3,8}\b|rgba?\(/);
  });
});
