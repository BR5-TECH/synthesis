/**
 * The width of the HLD outline pane (`HLE-hld-editor.md` HLE-FR-KQDM,
 * HLE-FR-VWTB, HLE-FR-CNSY, HLE-FR-PHJC). Pure functions: the bounds, the
 * width that a drag gives, and the width that a key gives.
 */

/** HLE-FR-ZXNE: the width of an outline that the author never resized. */
export const DEFAULT_OUTLINE_WIDTH = 264;
/** HLE-FR-VWTB: the narrowest outline. */
export const MIN_OUTLINE_WIDTH = 180;
/** HLE-FR-VWTB: the widest outline. */
export const MAX_OUTLINE_WIDTH = 480;
/** HLE-FR-VWTB: the width of the layout that the document column keeps. */
export const MIN_DOCUMENT_WIDTH = 480;
/** HLE-FR-PHJC: the change of one arrow key. */
export const OUTLINE_KEY_STEP = 16;
/** HLE-FR-DUSA: a layout narrower than this stacks the outline above the document. */
export const STACK_BELOW_WIDTH = 680;

/**
 * Whether the layout stacks the outline above the document. A width that is
 * not known yet (0 or less) does not stack.
 */
export function isStacked(layoutWidth: number): boolean {
  return layoutWidth > 0 && layoutWidth < STACK_BELOW_WIDTH;
}

/**
 * HLE-FR-VWTB: the widest outline that the layout allows. The layout gives
 * the document column its minimum first. Where it cannot give both, the
 * answer is the minimum width. A layout width that is not known yet (0 or
 * less) gives the fixed maximum.
 */
export function outlineMaxFor(layoutWidth: number): number {
  if (!(layoutWidth > 0)) return MAX_OUTLINE_WIDTH;
  return Math.max(MIN_OUTLINE_WIDTH, Math.min(MAX_OUTLINE_WIDTH, layoutWidth - MIN_DOCUMENT_WIDTH));
}

/** HLE-FR-VWTB: the width, whole pixels, within the bounds that the layout gives. */
export function clampOutlineWidth(width: number, layoutWidth: number): number {
  if (!Number.isFinite(width)) return Math.min(DEFAULT_OUTLINE_WIDTH, outlineMaxFor(layoutWidth));
  return Math.min(outlineMaxFor(layoutWidth), Math.max(MIN_OUTLINE_WIDTH, Math.round(width)));
}

/** A stored width, or the default where it is absent or not a number. */
export function storedOutlineWidth(value: number | undefined): number {
  return typeof value === "number" && Number.isFinite(value)
    ? Math.min(MAX_OUTLINE_WIDTH, Math.max(MIN_OUTLINE_WIDTH, Math.round(value)))
    : DEFAULT_OUTLINE_WIDTH;
}

/** HLE-FR-KQDM: the width that follows the pointer from where the drag began. */
export function outlineWidthForDrag(
  startWidth: number,
  startX: number,
  clientX: number,
  layoutWidth: number,
): number {
  return clampOutlineWidth(startWidth + (clientX - startX), layoutWidth);
}

/**
 * HLE-FR-PHJC: the width that a key gives, or `null` where the key is not one
 * of the splitter's keys.
 */
export function outlineWidthForKey(key: string, width: number, layoutWidth: number): number | null {
  switch (key) {
    case "ArrowLeft":
      return clampOutlineWidth(width - OUTLINE_KEY_STEP, layoutWidth);
    case "ArrowRight":
      return clampOutlineWidth(width + OUTLINE_KEY_STEP, layoutWidth);
    case "Home":
      return MIN_OUTLINE_WIDTH;
    case "End":
      return outlineMaxFor(layoutWidth);
    default:
      return null;
  }
}
