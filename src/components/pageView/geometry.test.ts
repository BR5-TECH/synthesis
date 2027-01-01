import { describe, expect, it } from "vitest";

import {
  DEFAULT_MARGINS,
  PAGE_WIDTH_PX,
  pageGeometry,
  pageProperties,
  pageScale,
  textHeight,
} from "./geometry";

describe("the size of a page", () => {
  it.each([
    ["the zoom level, where the page fits", 1.5, 2000, 1.5],
    ["the width of the column, less the field on each side", 1, 32 + PAGE_WIDTH_PX / 2, 0.5],
    ["the zoom level, in a column that has no width yet", 1, 0, 1],
  ])("PGV-FR-ZLDR: the scale is %s", (_name, zoom, column, scale) => {
    expect(pageScale(zoom, column)).toBeCloseTo(scale, 6);
  });

  it("PGV-FR-KXSD: a page is A4 portrait with the margins of the setting", () => {
    const page = pageGeometry(DEFAULT_MARGINS, 1);
    const inMm = (px: number) => Math.round((px / 96) * 25.4);
    expect([page.width, page.height].map(inMm)).toEqual([210, 297]);
    expect([page.top, page.bottom, page.left, page.right].map(inMm)).toEqual([35, 30, 30, 30]);
    expect(inMm(textHeight(pageGeometry({ top: 60, bottom: 5, left: 5, right: 5 }, 1)))).toBe(232);
  });

  it("PGV-FR-TFGO, PGV-FR-EOJN, PGV-FR-ZLDR: the text has the size of the export at each scale", () => {
    const at = (scale: number, name: string) =>
      parseFloat(pageProperties(pageGeometry(DEFAULT_MARGINS, scale))[name]);
    // 11 pt and 20.5 pt, in pixels.
    expect(at(1, "--pv-body")).toBeCloseTo(14.667, 2);
    expect(at(1, "--pv-h1-size")).toBeCloseTo(27.333, 2);
    expect(at(2, "--pv-body")).toBeCloseTo(29.333, 2);
    expect(at(1, "--pv-h2-before")).toBeCloseTo(24, 2);
    expect(at(1, "--pv-h2-after")).toBeCloseTo(12, 2);
    // 1.5 lines of Arial, whose line is 1.149 times its size.
    expect(at(1, "--pv-body-leading")).toBeCloseTo(1.72, 2);
    // `PageSetup::page_box` of the export gives 12643 twips.
    expect(at(1, "--pv-picture-height")).toBeCloseTo((12643 / 1440) * 96, 0);
    // `zoom` scales the picture, so its largest height does not change.
    expect(at(2, "--pv-picture-height")).toBeCloseTo(at(1, "--pv-picture-height"), 2);
  });
});
