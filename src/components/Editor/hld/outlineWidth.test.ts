import { describe, expect, it } from "vitest";

import {
  clampOutlineWidth,
  DEFAULT_OUTLINE_WIDTH,
  isStacked,
  outlineMaxFor,
  outlineWidthForDrag,
  outlineWidthForKey,
  storedOutlineWidth,
} from "./outlineWidth";

describe("the bounds of the outline width", () => {
  it("HLE-FR-VWTB: the width is at least 180 and at most 480", () => {
    expect(clampOutlineWidth(100, 1600)).toBe(180);
    expect(clampOutlineWidth(300, 1600)).toBe(300);
    expect(clampOutlineWidth(900, 1600)).toBe(480);
    expect(clampOutlineWidth(300.4, 1600)).toBe(300);
  });

  it("HLE-FR-VWTB: the document column keeps 480px of the layout", () => {
    expect(outlineMaxFor(1600)).toBe(480);
    expect(outlineMaxFor(900)).toBe(420);
    expect(outlineMaxFor(800)).toBe(320);
    expect(clampOutlineWidth(480, 800)).toBe(320);
  });

  it("HLE-FR-VWTB: where the layout cannot give both, the outline takes the minimum", () => {
    expect(outlineMaxFor(650)).toBe(180);
    expect(clampOutlineWidth(400, 650)).toBe(180);
  });

  it("HLE-FR-VWTB, HLE-FR-CNSY: a layout width that is not known gives the fixed bounds", () => {
    expect(outlineMaxFor(0)).toBe(480);
    expect(clampOutlineWidth(400, 0)).toBe(400);
  });

  it("HLE-FR-ZXNE: a width that is not stored, or not a number, is 264", () => {
    expect(storedOutlineWidth(undefined)).toBe(DEFAULT_OUTLINE_WIDTH);
    expect(storedOutlineWidth(Number.NaN)).toBe(264);
    expect(storedOutlineWidth(360)).toBe(360);
    expect(storedOutlineWidth(1000)).toBe(480);
    expect(storedOutlineWidth(10)).toBe(180);
    expect(clampOutlineWidth(Number.NaN, 1600)).toBe(264);
  });

  it("HLE-FR-CNSY, HLE-FR-DUSA: a layout narrower than 680px stacks the outline", () => {
    expect(isStacked(679)).toBe(true);
    expect(isStacked(680)).toBe(false);
    expect(isStacked(0)).toBe(false);
  });
});

describe("the drag and the keys", () => {
  it("HLE-FR-KQDM: the width follows the pointer from where the drag began", () => {
    expect(outlineWidthForDrag(264, 300, 340, 1600)).toBe(304);
    expect(outlineWidthForDrag(264, 300, 250, 1600)).toBe(214);
    expect(outlineWidthForDrag(264, 300, 2000, 1600)).toBe(480);
    expect(outlineWidthForDrag(264, 300, -2000, 1600)).toBe(180);
  });

  it("HLE-FR-PHJC: the arrow keys change the width by 16px, Home and End set the bounds", () => {
    expect(outlineWidthForKey("ArrowRight", 264, 1600)).toBe(280);
    expect(outlineWidthForKey("ArrowLeft", 264, 1600)).toBe(248);
    expect(outlineWidthForKey("Home", 264, 1600)).toBe(180);
    expect(outlineWidthForKey("End", 264, 1600)).toBe(480);
    expect(outlineWidthForKey("End", 264, 800)).toBe(320);
    expect(outlineWidthForKey("ArrowRight", 475, 1600)).toBe(480);
    expect(outlineWidthForKey("ArrowLeft", 185, 1600)).toBe(180);
    expect(outlineWidthForKey("a", 264, 1600)).toBeNull();
  });
});
