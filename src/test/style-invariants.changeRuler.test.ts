// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { blocksFor, decl, sheet } from "./cssRules";
import { CONTROL_MARK_PX } from "../components/ChangeRuler/ChangeRuler";

/**
 * Stylesheet invariants of the change ruler
 * (`../../specifications/ui/CRL-change-ruler.md`). jsdom computes no layout and
 * no cascade, so these are the facts no rendering test can see.
 */

const style = () => sheet("components/change-ruler.css");

function only(selector: string) {
  const blocks = blocksFor(style(), selector);
  expect(blocks, `no single rule for ${selector}`).toHaveLength(1);
  return blocks[0];
}

describe("the change ruler's stylesheet", () => {
  it("CRL-FR-AYPU: the ruler is a column of its own that does not shrink, and its track does not scroll", () => {
    const ruler = only(".change-ruler");
    expect(decl(ruler, "flex")).toBe("none");
    expect(decl(ruler, "align-self")).toBe("stretch");
    expect(decl(ruler, "overflow")).toBeNull();
    expect(decl(only(".change-ruler__track"), "position")).toBe("absolute");
  });

  it("CRL-FR-FAQI: an empty ruler takes no room", () => {
    expect(decl(only(".change-ruler[data-empty]"), "display")).toBe("none");
  });

  it("CRL-FR-CIIN: added is green, removed red, and changed is half red, half green", () => {
    expect(decl(only('.change-ruler__mark[data-kind="add"]'), "background")).toContain("--ok");
    expect(decl(only('.change-ruler__mark[data-kind="del"]'), "background")).toContain("--danger");
    const mod = decl(only('.change-ruler__mark[data-kind="mod"]'), "background") ?? "";
    // Red on the left half, green on the right.
    expect(mod).toMatch(/to right,.*--danger\) 50%.*--ok\) 50%/);
  });

  it("DCR-FR-BQNL, DCR-FR-28: the mark under review is larger and stronger, a lost one is drawn back", () => {
    const base = only(".change-ruler__mark--control");
    const focused = only('.change-ruler__mark--control[data-focused="true"]');
    // The clamp that keeps the last control mark on the track uses this size.
    expect(decl(focused, "min-height")).toBe(`${CONTROL_MARK_PX}px`);
    expect(parseFloat(decl(focused, "min-height")!)).toBeGreaterThan(parseFloat(decl(base, "min-height")!));
    expect(decl(focused, "opacity")).toBe("1");
    const lost = only('.change-ruler__mark--control[data-lost="true"]');
    expect(parseFloat(decl(lost, "opacity")!)).toBeLessThan(parseFloat(decl(base, "opacity")!));
    expect(decl(only(".change-ruler__mark--control:focus-visible"), "outline")).toBeTruthy();
  });

  it("CRL-FR-FBFM: the band lets a click through to the track", () => {
    expect(decl(only(".change-ruler__band"), "pointer-events")).toBe("none");
  });

  it("DFV-FR-EQOM, OCW-FR-ZOQJ: the frames put the scroller and the ruler in one row that fills the column", () => {
    for (const frame of [".diff-view__frame", ".openspec-change__frame"]) {
      const block = only(frame);
      expect(decl(block, "display")).toBe("flex");
      expect(decl(block, "min-height")).toBe("0");
      expect(decl(block, "flex")).toBe("1 1 auto");
    }
    // A flex item's min-width: auto would let a long line push the ruler out.
    expect(decl(only(".diff-view__frame > .diff-view__body"), "min-width")).toBe("0");
  });
});
