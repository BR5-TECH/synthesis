/**
 * The size of a page of the page view (`PGV-page-view.md` PGV-FR-KXSD,
 * PGV-FR-TFGO, PGV-FR-ZLDR), in CSS pixels at the scale of the page.
 *
 * The values are those of the DOCX export. They come from `page.cases.json`,
 * which a Rust test compares with the export (PGV-FR-BZEI).
 */
import type { DocxMarginsMm } from "../../types";
import values from "./page.cases.json";

const PX_PER_INCH = 96;
const MM_PER_INCH = 25.4;
const TWIPS_PER_INCH = 1440;
const PT_PER_INCH = 72;

/** The band of field between two pages, at each scale. */
export const PAGE_BAND_PX = 24;
/** The field that stays on each side of a page (EDT-FR-63). */
export const PAGE_INSET_PX = 16;

/**
 * The height of one line of the font, as a multiple of its size. A word
 * processor multiplies this height, and not the font size, by the line height
 * of a paragraph. CSS multiplies the font size, so the page view needs it.
 */
const FONT_LINE = { body: 1.149, code: 1.133 };

export const DEFAULT_MARGINS: DocxMarginsMm = values.defaultMarginsMm;

export interface PageGeometry {
  /** The page on screen, relative to its size on paper. */
  scale: number;
  width: number;
  height: number;
  top: number;
  bottom: number;
  left: number;
  right: number;
  band: number;
}

const mm = (value: number, scale: number) => (value / MM_PER_INCH) * PX_PER_INCH * scale;
const twips = (value: number, scale: number) => (value / TWIPS_PER_INCH) * PX_PER_INCH * scale;
const pt = (value: number, scale: number) => (value / PT_PER_INCH) * PX_PER_INCH * scale;

/** The width of an A4 page at 100%. */
export const PAGE_WIDTH_PX = twips(values.page.widthTwips, 1);

/**
 * PGV-FR-ZLDR: the scale of a page. It is the zoom level, or less where the
 * page is wider than its column. A column with no width yet sets no limit.
 */
export function pageScale(zoom: number, columnWidth: number): number {
  const room = columnWidth - PAGE_INSET_PX * 2;
  return room > 0 ? Math.min(zoom, room / PAGE_WIDTH_PX) : zoom;
}

/** PGV-FR-KXSD: the page with `margins`, at `scale`. */
export function pageGeometry(margins: DocxMarginsMm, scale: number): PageGeometry {
  return {
    scale,
    width: twips(values.page.widthTwips, scale),
    height: twips(values.page.heightTwips, scale),
    top: mm(margins.top, scale),
    bottom: mm(margins.bottom, scale),
    left: mm(margins.left, scale),
    right: mm(margins.right, scale),
    band: PAGE_BAND_PX,
  };
}

/** The height of the text area of a page. */
export function textHeight(page: PageGeometry): number {
  return page.height - page.top - page.bottom;
}

/**
 * The custom properties that `page-view.css` reads: the page and the
 * typography of the export, in pixels at the scale of the page.
 */
export function pageProperties(page: PageGeometry): Record<string, string> {
  const s = page.scale;
  const px = (value: number) => `${value.toFixed(3)}px`;
  const bodyLine = values.bodyPt * values.bodyLineHeight;
  // PGV-FR-EOJN, DXP-FR-HKFT: a picture leaves room for the space after its
  // paragraph and for one body line. It is an unscaled length, because the
  // `zoom` of the picture scales it.
  const pictureHeight = (textHeight(page) - pt(values.paragraphAfterPt + bodyLine, s)) / s;
  const properties: Record<string, string> = {
    "--pv-scale": String(s),
    "--pv-width": px(page.width),
    "--pv-height": px(page.height),
    "--pv-top": px(page.top),
    "--pv-bottom": px(page.bottom),
    "--pv-left": px(page.left),
    "--pv-right": px(page.right),
    "--pv-band": px(page.band),
    "--pv-picture-height": px(Math.max(1, pictureHeight)),
    "--pv-body": px(pt(values.bodyPt, s)),
    "--pv-body-leading": String(values.bodyLineHeight * FONT_LINE.body),
    "--pv-break-line": px(pt(bodyLine, s)),
    "--pv-paragraph-after": px(pt(values.paragraphAfterPt, s)),
    "--pv-heading-leading": String(values.headingLineHeight * FONT_LINE.body),
    "--pv-item-gap": px(pt(values.listItemGapPt, s)),
    "--pv-block-after": px(pt(values.blockAfterPt, s)),
    "--pv-rule-space": px(pt(values.ruleSpacePt, s)),
    "--pv-code": px(pt(values.codePt, s)),
    "--pv-code-leading": String(values.codeLineHeight * FONT_LINE.code),
    "--pv-indent": px(twips(values.indentTwips, s)),
  };
  values.headings.forEach((heading, index) => {
    const name = `--pv-h${index + 1}`;
    properties[`${name}-size`] = px(pt(heading.sizePt, s));
    properties[`${name}-before`] = px(pt(heading.beforePt, s));
    properties[`${name}-after`] = px(pt(heading.afterPt, s));
  });
  return properties;
}

const headingOf = (level: number) => values.headings[Math.min(Math.max(level, 1), 6) - 1];

/** The space that the export puts before a heading, in pixels. */
export function headingBefore(level: number, scale: number): number {
  return pt(headingOf(level).beforePt, scale);
}

/**
 * The part of a line of text that is space between lines. A word processor lets
 * it hang below the last line of a page. `heading` is a level, or 0 for a
 * paragraph.
 */
export function lineSpace(heading: number, scale: number): number {
  const size = heading > 0 ? headingOf(heading).sizePt : values.bodyPt;
  const multiple = heading > 0 ? values.headingLineHeight : values.bodyLineHeight;
  return pt(size * FONT_LINE.body * (multiple - 1), scale);
}
