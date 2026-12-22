// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { blocksFor, decl, sheet } from "./cssRules";

/**
 * Stylesheet invariants of the graduation run region's layout: the pinned foot
 * bar, the bounded path lists, and the two columns, the motion and the scroll
 * of the run timeline. Also the destination toggle of the graduation
 * start dialog.
 *
 * One part of the group `./cssRules.ts` heads. jsdom applies no stylesheet, so
 * a component test passes the same with each of these rules removed.
 */

/** Every rule of a sheet, the rules inside an at-rule included. */
function rulesOf(css: string): Array<{ selector: string; block: string }> {
  return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, block]) => ({
    selector: selector.trim(),
    block,
  }));
}

describe("the graduation run region's layout", () => {
  it("GRU-FR-OZAR: the action row is a foot bar pinned to the region's bottom edge", () => {
    const css = sheet("components.css");
    const [foot] = blocksFor(css, ".graduation__foot");
    expect(foot, "no rule for .graduation__foot").toBeDefined();
    expect(decl(foot, "position")).toBe("sticky");
    // At the region's bottom edge, not at its padding: a sticky box is held
    // inside the scroller's padding, so it sticks at minus that padding.
    expect(decl(foot, "bottom")).toBe("-8px");
    // A scrolling box in a flex column shrinks to a strip without this.
    expect(decl(foot, "flex")).toBe("none");
    // Held at the foot of a region whose content is short.
    expect(decl(foot, "margin")).toMatch(/^auto\b/);
    // Opaque, so the content that scrolls under it does not show through.
    expect(decl(foot, "background")).toBe("var(--bg-panel)");
    // A tall foot scrolls inside itself rather than filling a short region.
    expect(decl(foot, "max-height")).toBe("50%");
    expect(decl(foot, "overflow-y")).toBe("auto");
    // The region it is pinned in is what scrolls, and a control the keyboard
    // moves to is scrolled clear of the foot rather than under it.
    const regions = blocksFor(css, ".graduation__run");
    expect(decl(regions[0], "overflow")).toBe("auto");
    // `margin-top: auto` holds the foot down only in a flex column.
    expect(decl(regions[0], "display")).toBe("flex");
    expect(decl(regions[0], "flex-direction")).toBe("column");
    // Above the content that it covers.
    expect(Number(decl(foot, "z-index"))).toBeGreaterThan(0);
    expect(regions.map((block) => decl(block, "scroll-padding-bottom"))).toContain("56px");
  });

  it("GRU-FR-TXLW: a path list scrolls inside a bounded box and never sideways", () => {
    const css = sheet("components.css");
    const [box] = blocksFor(css, ".graduation__paths");
    expect(box, "no rule for .graduation__paths").toBeDefined();
    expect(decl(box, "max-height")).toBe("240px");
    expect(decl(box, "overflow-y")).toBe("auto");
    expect(decl(box, "overflow-x")).toBe("hidden");
    // A long name ellipsizes in the row rather than widening the box.
    const [name] = blocksFor(css, ".tree-row__name");
    expect(decl(name, "text-overflow")).toBe("ellipsis");
    expect(decl(name, "white-space")).toBe("nowrap");
  });

  it("GRU-FR-SOIJ: the progress line is one line with an ellipsis, under a muted label", () => {
    const css = sheet("components.css");
    const [text] = blocksFor(css, ".graduation__progress-text");
    expect(text, "no rule for .graduation__progress-text").toBeDefined();
    expect(decl(text, "white-space")).toBe("nowrap");
    expect(decl(text, "overflow")).toBe("hidden");
    expect(decl(text, "text-overflow")).toBe("ellipsis");
    expect(decl(text, "min-width")).toBe("0");
    const [label] = blocksFor(css, ".graduation__progress-label");
    expect(label, "no rule for .graduation__progress-label").toBeDefined();
    expect(decl(label, "color")).toBe("var(--fg-3)");
  });

  it("RTL-FR-YTEV: the timeline takes what the side column leaves, and the side column goes below it where both do not fit", () => {
    const css = sheet("components.css");
    const [columns] = blocksFor(css, ".run-timeline__columns");
    expect(columns, "no rule for .run-timeline__columns").toBeDefined();
    expect(decl(columns, "display")).toBe("flex");
    expect(decl(columns, "flex-wrap")).toBe("wrap");
    const [timeline] = blocksFor(css, ".run-timeline__columns > .run-tl");
    const [side] = blocksFor(css, ".run-timeline__side");
    // `100%` lets each one shrink in a region that is narrower than its basis,
    // so nothing scrolls sideways.
    expect(decl(timeline, "flex")).toBe("999 1 min(600px, 100%)");
    expect(decl(side, "flex")).toBe("1 1 min(340px, 100%)");
    // The content does not hold either one open past its share.
    expect(decl(timeline, "min-width")).toBe("0");
    expect(decl(side, "min-width")).toBe("0");
    // RTL-FR-GIHW: a side column with nothing in it takes no space.
    expect(decl(blocksFor(css, ".run-timeline__side:empty")[0], "display")).toBe("none");
  });

  it("RTL-FR-AEKL: the live mark is the only motion, and it stops under the reduced motion setting", () => {
    const css = sheet("components.css");
    const own = rulesOf(css).filter(({ selector }) =>
      /\.run-(timeline|strip|tl|ledger)(?![a-z])/.test(selector),
    );
    expect(own.length).toBeGreaterThan(50);
    for (const { selector, block } of own) {
      for (const prop of ["animation", "animation-name", "transition", "transition-property"]) {
        expect(decl(block, prop), `${selector} ${prop}`).toBeNull();
      }
    }
    const [live] = blocksFor(css, ".dot--live");
    expect(decl(live, "animation")).toBeTruthy();
    const reduced = css.match(
      /@media \(prefers-reduced-motion: reduce\)\s*\{(?:[^{}]*\{[^{}]*\})*?[^{}]*\.dot--live\s*\{([^{}]*)\}/,
    );
    expect(reduced, "the live mark moves under reduced motion").not.toBeNull();
    expect(decl(reduced![1], "animation")).toBe("none");
  });

  it("RTL-FR-NVFD: the timeline and the ledgers have no scroll of their own, so the region is what scrolls", () => {
    const css = sheet("components.css");
    // A box that scrolls inside the region is a second scroll position for one
    // text, and it keeps a header from coming into view in the region.
    for (const { selector, block } of rulesOf(css).filter((rule) =>
      /\.run-(timeline|tl|ledger)(?![a-z])/.test(rule.selector),
    )) {
      expect(decl(block, "max-height"), selector).toBeNull();
      // One line that ellipsizes clips its own text; it scrolls nothing.
      if (decl(block, "text-overflow") === "ellipsis") continue;
      for (const prop of ["overflow", "overflow-x", "overflow-y"]) {
        expect(decl(block, prop), `${selector} ${prop}`).toBeNull();
      }
    }
  });
});

describe("the destination toggle of the graduation start dialog", () => {
  it("GSD-FR-BZHW: the four segments are one row of equal width that does not wrap", () => {
    const css = sheet("components.css");
    const rows = blocksFor(css, ".graduation-start__destination-row");
    // One rule only, so a second rule cannot bring a wrapping row back.
    expect(rows).toHaveLength(1);
    expect(decl(rows[0], "display")).toBe("grid");
    expect(decl(rows[0], "grid-template-columns")).toBe("repeat(4, minmax(0, 1fr))");
    const [option] = blocksFor(css, ".graduation-start__destination-option");
    expect(option, "no rule for .graduation-start__destination-option").toBeDefined();
    expect(decl(option, "white-space")).toBe("nowrap");
    // A grid track does not shrink below the content of its item without this.
    expect(decl(option, "min-width")).toBe("0");
  });

  it("GSD-FR-DCLQ: the two-segment Implement as row splits its width in two equal tracks", () => {
    const css = sheet("components.css");
    const rows = blocksFor(css, ".graduation-start__destination-row--two");
    expect(rows).toHaveLength(1);
    expect(decl(rows[0], "grid-template-columns")).toBe("repeat(2, minmax(0, 1fr))");
    // The modifier comes after the base rule, so the cascade takes its tracks.
    expect(css.indexOf(".graduation-start__destination-row--two")).toBeGreaterThan(
      css.indexOf(".graduation-start__destination-row {"),
    );
  });

  it("GSD-FR-BZHW, GSD-FR-WMTD: the chosen segment shows by fill and by weight", () => {
    const [chosen] = blocksFor(
      sheet("components.css"),
      '.graduation-start__destination-option[data-active="true"]',
    );
    expect(chosen, "no rule for the chosen segment").toBeDefined();
    expect(decl(chosen, "background")).toBe("var(--bg-active)");
    expect(decl(chosen, "font-weight")).toBe("var(--fw-semi)");
  });
});
