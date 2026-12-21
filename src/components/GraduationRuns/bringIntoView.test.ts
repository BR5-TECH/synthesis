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

/** A header at `top` in a scroller that is 400px high and starts at 100px. */
function headerAt(top: number) {
  const scroller = document.createElement("div");
  scroller.style.overflowY = "auto";
  const node = document.createElement("div");
  scroller.append(node);
  document.body.append(scroller);
  const rect = (y: number, height: number) => () => new DOMRect(0, y, 300, height);
  scroller.getBoundingClientRect = rect(100, 400);
  node.getBoundingClientRect = rect(top, 24);
  const scroll = vi.fn();
  node.scrollIntoView = scroll;
  return { node, scroll };
}

describe("an entry brought into view", () => {
  it.each([
    ["above the view", 40],
    ["in the lower half", 420],
    ["under the view", 700],
  ])("RTL-FR-PEZC: a header %s goes to the top, so its content shows", (_label, top) => {
    const { node, scroll } = headerAt(top);
    bringIntoView(node, false);
    expect(scroll).toHaveBeenCalledWith({ block: "start", inline: "nearest" });
  });

  it("RTL-FR-PEZC, RTL-FR-LILR: a header in the upper half stays where it is", () => {
    const { node, scroll } = headerAt(150);
    bringIntoView(node, false);
    expect(scroll).not.toHaveBeenCalled();
  });

  it("RTL-FR-NVFD: the header of a pass that closed moves by the least that shows it", () => {
    const { node, scroll } = headerAt(150);
    bringIntoView(node, true);
    expect(scroll).toHaveBeenCalledWith({ block: "nearest", inline: "nearest" });
  });
});
