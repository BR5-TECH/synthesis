/** The layout rules of the Dashboard that no rendered test can see: jsdom has no layout. */
import { describe, expect, it } from "vitest";

import { blocksFor, decl, sheet } from "../../test/cssRules";
import { ROW_HEIGHT } from "./timeline/timelineModel";

const css = ["page", "line", "cards"].map((name) => sheet(`kit/dashboard-${name}.css`)).join("\n");
/** The value of `prop` of `selector`. A rule that is gone fails the test. */
function value(selector: string, prop: string): string | null {
  const blocks = blocksFor(css, selector);
  expect(blocks, selector).not.toEqual([]);
  return blocks.map((block) => decl(block, prop)).filter((v) => v !== null).pop() ?? null;
}

describe("the layout of the Dashboard", () => {
  it("DSH-FR-CVQS, DSH-FR-QPZM: the conversation keeps 420px, the side cannot take them, and the column is at most 720px", () => {
    expect(value(".dash-main", "min-width")).toBe("420px");
    expect(value(".dash-side", "max-width")).toBe("calc(100% - 420px)");
    for (const side of ["--talk-start", "--talk-end"]) expect(value(".dash-talk", side)).toMatch(/, \(100% - 720px\) \/ 2\)$/);
    expect(value(".dash-talk .dds-stream__column", "margin")).toBe("0 var(--talk-end) 0 var(--talk-start)");
  });

  it("DSD-FR-YRMU: the side shows one thing, with no list of the others", () => {
    for (const part of [".fac-tasks__list", ".fac-run__rail", ".page-ruler"]) expect(value(`.dash-side ${part}`, "display"), part).toBe("none");
  });

  it("DSH-FR-YDRX: a quiet row is grey, with no border and no ground, and two of them stand close", () => {
    for (const row of [".dash-quiet", ".dash-decisions", ".dash-dream", ".dash-event"]) {
      expect(value(row, "color"), row).toBe("var(--fg-3)");
      for (const prop of ["background", "border"]) expect(value(row, prop), row).toBeNull();
    }
    expect(value(".dash-quiets", "gap")).toBe("var(--sp-1)");
    // The token has 4.15:1 on the canvas of the dark theme.
    expect(css).toMatch(/\[data-theme="dark"\] :is\(\.dash-page, \.dash-talk\) \{ --fg-3: /);
  });

  it("DSH-FR-HRTU: nothing in the page makes the tab around it scroll", () => {
    expect(value(".dash-page", "overflow")).toBe("clip");
    expect(value(".dash-talk .comment-card__messages", "position")).toBe("relative");
  });

  it("TLN-FR-EKXS, TLN-FR-QSMU: the timeline floats with no ground and no border, and its rows have the heights that the folding uses", () => {
    expect(value(".dash-timeline", "position")).toBe("absolute");
    for (const prop of ["background", "border"]) expect(value(".dash-timeline", prop)).toBeNull();
    expect({
      mark: value(".dash-timeline__row", "height"),
      day: value('.dash-timeline__row:not([data-row="mark"])', "height"),
      dayWithMonth: value(".dash-timeline__row[data-month]", "height"),
      fold: value('.dash-timeline__row:not([data-row="mark"])', "height"),
    }).toEqual(Object.fromEntries(Object.entries(ROW_HEIGHT).map(([row, height]) => [row, `${height}px`])));
  });

  it("TLN-FR-AZGJ: a decision is filled, an open topic is an outline, and a talk is a dash", () => {
    expect(value(".dash-timeline__row i", "background")).toBe("var(--accent)");
    expect(value('.dash-timeline__row[data-mark="open"] i', "border")).toBe("2px solid var(--accent)");
    expect(value('.dash-timeline__row[data-mark="talk"] i', "height")).toBe("3px");
  });

  it("PRL-FR-PFQB: the ground and the border tell the kinds of a mark apart", () => {
    const form = (kind: string) => {
      const at = `.dash-mark[data-kind="${kind}"]`;
      return [value(at, "background"), value(at, "border") ?? value(at, "border-style")];
    };
    expect({ merged: form("merged"), you: form("you"), agent: form("agent"), waits: form("waits"), failed: form("failed") }).toEqual({
      merged: ["var(--ok)", null],
      you: ["var(--accent)", null],
      agent: ["var(--live)", null],
      waits: [null, "dashed"],
      failed: [null, "2px solid var(--danger)"],
    });
    expect(value(".dash-mark", "border")).toMatch(/^1px solid/);
  });

  it("TLN-FR-LNXG: a system that asks for reduced motion gets none from the timeline", () => {
    const reduced = css.split("@media (prefers-reduced-motion: no-preference)");
    expect(reduced).toHaveLength(2);
    // Each motion of the timeline stands in that part alone.
    expect(reduced[0]).not.toMatch(/\.dash-timeline[^{]*\{[^}]*(animation|transition):/);
  });
});
