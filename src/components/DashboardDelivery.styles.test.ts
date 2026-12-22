import { describe, expect, it } from "vitest";
import { blocksFor, decl, sheet } from "../test/cssRules";

/**
 * The Delivery widget's visual requirements that live in the stylesheet alone.
 * Vitest applies no CSS, so a component test cannot see these.
 */
const css = sheet("kit.css");

function only(selector: string): string {
  const blocks = blocksFor(css, selector);
  expect(blocks, `expected one rule for ${selector}`).toHaveLength(1);
  return blocks[0];
}

/** The first rule of a selector, which the media queries that follow it may repeat. */
function baseRule(selector: string): string {
  const blocks = blocksFor(css, selector);
  expect(blocks.length, `expected a rule for ${selector}`).toBeGreaterThan(0);
  return blocks[0];
}

describe("the milestone card (DSH-FR-NNWM, DSH-FR-BBRC)", () => {
  it("DSH-FR-BBRC: the in progress · blocked line wraps inside the card and does not run past its border", () => {
    const line = only(".dash-delivery__current-line");
    expect(decl(line, "white-space")).toBe("normal");
    expect(decl(line, "overflow-wrap")).toBe("anywhere");
  });

  it("DSH-FR-NNWM: a card of the axis has the fixed width of its slot, so its content must wrap to fit", () => {
    const card = only(".dash-delivery__milestone");
    expect(decl(card, "box-sizing")).toBe("border-box");
    expect(decl(card, "white-space")).toBeNull();
  });

  it("DSH-FR-XEPT, DSH-FR-LYQP: the button fills its wrapper, which takes the place and draws no box of its own", () => {
    const card = only(".dash-delivery__milestone");
    expect(decl(card, "width")).toBe("100%");
    expect(decl(card, "position")).toBeNull();
    const wrapper = only(".dash-delivery__card");
    expect(decl(wrapper, "position")).toBe("relative");
    for (const prop of ["border", "background", "padding", "box-shadow"]) {
      expect(decl(wrapper, prop), prop).toBeNull();
    }
    expect(decl(only(".dash-delivery__labels > .dash-delivery__card"), "position")).toBe("absolute");
    expect(decl(only(".dash-delivery__step .dash-delivery__card"), "width")).toBe("168px");
  });
});

describe("the map control of a card (DSH-FR-XEPT, DSH-FR-LYQP)", () => {
  it("DSH-FR-XEPT: the control hides by opacity, so it stays in the tab order, and a transition shows it", () => {
    const control = baseRule(".dash-delivery__map");
    expect(decl(control, "opacity")).toBe("0");
    expect(decl(control, "display")).not.toBe("none");
    expect(decl(control, "visibility")).toBeNull();
    expect(decl(control, "transition")).toContain("opacity");
  });

  it("DSH-FR-XEPT: the pointer over the card and the keyboard focus in the card show the control", () => {
    const hover = blocksFor(css, ".dash-delivery__card:hover .dash-delivery__map");
    const focus = blocksFor(css, ".dash-delivery__card:focus-within .dash-delivery__map");
    expect(hover).toHaveLength(1);
    expect(focus).toHaveLength(1);
    expect(decl(hover[0], "opacity")).toBe("1");
    expect(decl(focus[0], "opacity")).toBe("1");
  });

  it("DSH-FR-XEPT: a device with no hover always shows the control", () => {
    const rule = css.match(/@media \(hover: none\)\s*\{\s*\.dash-delivery__map\s*\{([^{}]*)\}\s*\}/);
    expect(rule, "expected a (hover: none) rule for the map control").not.toBeNull();
    expect(decl(rule![1], "opacity")).toBe("1");
  });

  it("DSH-FR-XEPT: the reveal does not animate where the author asks for reduced motion", () => {
    const rule = css.match(
      /@media \(prefers-reduced-motion: reduce\)\s*\{\s*\.dash-delivery__map\s*\{([^{}]*)\}\s*\}/,
    );
    expect(rule, "expected a reduced-motion rule for the map control").not.toBeNull();
    expect(decl(rule![1], "transition")).toBe("none");
  });

  it("DSH-FR-LYQP: the control floats at the top trailing corner of its card, in the scrolled content", () => {
    const control = baseRule(".dash-delivery__map");
    expect(decl(control, "position")).toBe("absolute");
    expect(decl(control, "top")).not.toBeNull();
    expect(decl(control, "right")).not.toBeNull();
  });

  it("DSH-FR-LYQP: the name line keeps clear of the control, and the control sits above the due date and the bar", () => {
    const px = (v: string | null) => Number.parseFloat(v ?? "NaN");
    const control = baseRule(".dash-delivery__map");
    const button = only(".dash-delivery__map-button");
    const nameLine = only(".dash-delivery__name-line");
    const padding = px(decl(nameLine, "padding-right"));
    // The card has 8px of padding. The control reaches into the card by its right offset and its width.
    expect(padding + 8).toBeGreaterThanOrEqual(px(decl(control, "right")) + px(decl(button, "width")));
    // The card has 6px of padding and a name line of about 18px, so the due date starts below 27px.
    expect(px(decl(control, "top")) + px(decl(button, "height"))).toBeLessThanOrEqual(27);
  });
});
