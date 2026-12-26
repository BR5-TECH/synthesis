/** The layout rules of the Dashboard that no rendered test can see: jsdom has no layout. */
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = ["page", "line", "cards"].map((name) => readFileSync(`src/styles/kit/dashboard-${name}.css`, "utf8")).join("\n");
/** The declarations of the first rule of `selector`. */
const rule = (selector: string) => css.split(`${selector} {`)[1]?.split("}")[0] ?? "";

describe("the layout of the Dashboard", () => {
  it("DSH-FR-CVQS: the conversation keeps 420px, and the side cannot take them", () => {
    expect(rule(".dash-main")).toContain("min-width: 420px");
    expect(rule(".dash-side")).toContain("max-width: calc(100% - 420px)");
  });

  it("DSH-FR-QPZM, DSH-FR-CVQS: the column is at most 720px", () => {
    expect(rule(".dash-talk .dds-stream__column")).toContain("min(720px,");
  });

  it("DSH-FR-HRTU: nothing in the page makes the tab around it scroll", () => {
    expect(rule(".dash-page")).toContain("overflow: clip");
    expect(rule(".dash-talk .comment-card__messages")).toContain("position: relative");
  });

  it("TLN-FR-EKXS: the timeline has no ground and no border", () => {
    expect(rule(".dash-timeline")).not.toMatch(/background|border/);
  });

  it("PRL-FR-PFQB: each kind of a mark has a form of its own", () => {
    const forms = ["merged", "you", "agent", "waits", "failed", "none"].map((kind) => css.includes(`.dash-mark[data-kind="${kind}"]`) || kind === "none");
    expect(forms).not.toContain(false);
  });

  it("TLN-FR-LNXG: a system that asks for reduced motion gets no animation", () => {
    const animated = css.includes("animation:");
    expect(!animated || css.includes("prefers-reduced-motion")).toBe(true);
  });
});
