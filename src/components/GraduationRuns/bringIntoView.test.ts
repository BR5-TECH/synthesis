// @vitest-environment jsdom
/**
 * Where an entry of the timeline goes when it is brought into view
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-PEZC, RTL-FR-NVFD).
 * jsdom has no layout, so the test gives each element its place.
 */
import { afterEach, describe, expect, it, vi } from "vitest";

import { bringIntoView } from "./bringIntoView";

afterEach(() => {
  document.body.replaceChildren();
});

/**
 * A header of 24px at `top` of the window. Its scroller starts at 100px and is
 * 400px high, with a foot bar of 56px, and stands at a scroll position of 1000.
 */
function headerAt(top: number) {
  const panel = document.createElement("div");
  panel.style.overflowY = "hidden";
  const scroller = document.createElement("div");
  scroller.style.overflowY = "auto";
  scroller.style.setProperty("scroll-padding-bottom", "56px");
  const node = document.createElement("div");
  scroller.append(node);
  panel.append(scroller);
  document.body.append(panel);
  Object.defineProperty(scroller, "clientHeight", { value: 400 });
  scroller.getBoundingClientRect = () => new DOMRect(0, 100, 300, 400);
  node.getBoundingClientRect = () => new DOMRect(0, top, 300, 24);
  scroller.scrollTop = 1000;
  return { node, scroller, panel };
}

describe("an entry brought into view", () => {
  it.each([
    ["above the view", 40, 940],
    ["in the lower half", 420, 1320],
    ["under the view", 700, 1600],
  ])("RTL-FR-PEZC: a header %s goes to the top, so its content shows", (_label, top, position) => {
    const { node, scroller } = headerAt(top);
    bringIntoView(node, false);
    expect(scroller.scrollTop).toBe(position);
  });

  it("RTL-FR-PEZC, RTL-FR-LILR: a header in the upper half stays where it is", () => {
    const { node, scroller } = headerAt(150);
    bringIntoView(node, false);
    expect(scroller.scrollTop).toBe(1000);
  });

  it.each([
    ["in view", 300, 1000],
    ["above the view", 40, 940],
    // The view ends at 500, and the foot bar covers its last 56px.
    ["behind the foot bar", 450, 1030],
  ])("RTL-FR-NVFD: a pass that closed, with its header %s, moves by the least", (_label, top, position) => {
    const { node, scroller } = headerAt(top);
    bringIntoView(node, true);
    expect(scroller.scrollTop).toBe(position);
  });

  it("RTL-FR-PEZC: only the scroller of the region moves", () => {
    const { node, panel } = headerAt(700);
    const native = vi.fn();
    node.scrollIntoView = native;
    bringIntoView(node, false);
    expect(panel.scrollTop).toBe(0);
    expect(native).not.toHaveBeenCalled();
  });

  it("RTL-FR-PEZC: with no scroller nothing moves", () => {
    const node = document.createElement("div");
    document.body.append(node);
    expect(() => bringIntoView(node, false)).not.toThrow();
  });
});
