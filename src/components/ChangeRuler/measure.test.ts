// @vitest-environment jsdom
/**
 * The geometry of the change ruler
 * (`../../../specifications/ui/CRL-change-ruler.md`).
 */
import { describe, expect, it } from "vitest";

import {
  bandFor,
  changeProps,
  collectHunkElements,
  collectMarkedElements,
  collectRuns,
  markScrollTarget,
  pairChange,
  scrollTargetFor,
  toRulerMarks,
  MARK_HEADROOM_PX,
  MIN_MARK_PX,
  type ChangeElement,
} from "./measure";

/** An element whose box is `top`..`top + height` in viewport pixels. */
function box(top: number, height: number, attrs: Record<string, string> = {}): HTMLElement {
  const el = document.createElement("div");
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  el.getBoundingClientRect = () => ({ top, height, bottom: top + height }) as DOMRect;
  return el;
}

/** A scroller whose visible part starts at `top`, scrolled to `scrollTop`. */
function scroller(top: number, scrollTop: number): HTMLElement {
  const el = box(top, 100);
  Object.defineProperty(el, "scrollTop", { value: scrollTop });
  return el;
}

describe("collectRuns (CRL-FR-DCWR)", () => {
  it("CRL-FR-DCWR: places a run in content pixels, whatever the scroll offset", () => {
    // The scroller starts 50 px down the viewport and is scrolled by 200 px, so
    // an element 30 px below its top is at 230 px of the content.
    const runs = collectRuns(scroller(50, 200), [{ element: box(80, 20), kind: "add" }]);
    expect(runs).toEqual([{ top: 230, height: 20, kind: "add" }]);
  });

  it("CRL-FR-DCWR: merges adjacent rows of one kind into one run", () => {
    const rows: ChangeElement[] = [
      { element: box(0, 10), kind: "add" },
      { element: box(10, 10), kind: "add" },
      { element: box(20, 10), kind: "add" },
    ];
    expect(collectRuns(scroller(0, 0), rows)).toEqual([{ top: 0, height: 30, kind: "add" }]);
  });

  it("CRL-FR-DCWR: keeps rows of another kind, or rows with a gap, apart", () => {
    const rows: ChangeElement[] = [
      { element: box(0, 10), kind: "del" },
      { element: box(10, 10), kind: "add" },
      { element: box(50, 10), kind: "add" },
    ];
    expect(collectRuns(scroller(0, 0), rows)).toEqual([
      { top: 0, height: 10, kind: "del" },
      { top: 10, height: 10, kind: "add" },
      { top: 50, height: 10, kind: "add" },
    ]);
  });

  it("CRL-FR-DCWR: treats rows that touch within one pixel as adjacent", () => {
    const rows: ChangeElement[] = [
      { element: box(0, 10), kind: "add" },
      { element: box(11, 10), kind: "add" },
      { element: box(23, 10), kind: "add" },
    ];
    expect(collectRuns(scroller(0, 0), rows)).toEqual([
      { top: 0, height: 21, kind: "add" },
      { top: 23, height: 10, kind: "add" },
    ]);
  });

  it("CRL-FR-DCWR: sorts runs by their place, not by the order they were found", () => {
    const rows: ChangeElement[] = [
      { element: box(60, 10), kind: "del" },
      { element: box(0, 10), kind: "add" },
    ];
    expect(collectRuns(scroller(0, 0), rows).map((r) => r.top)).toEqual([0, 60]);
  });

  it("CRL-FR-DCWR: the parts of one id are one run, whatever lies between them", () => {
    const rows: ChangeElement[] = [
      { element: box(0, 10), kind: "mod", id: "h1" },
      { element: box(40, 10), kind: "mod", id: "h1" },
      { element: box(20, 5), kind: "add" },
    ];
    expect(collectRuns(scroller(0, 0), rows)).toEqual([
      { top: 0, height: 50, kind: "mod", id: "h1" },
      { top: 20, height: 5, kind: "add" },
    ]);
  });

  it("CRL-FR-DCWR: a change under a hidden part draws no mark at the top", () => {
    const hidden = box(0, 0);
    hidden.checkVisibility = () => false;
    const shown = box(40, 10);
    shown.checkVisibility = () => true;
    const runs = collectRuns(scroller(0, 0), [
      { element: hidden, kind: "add" },
      { element: shown, kind: "del" },
    ]);
    expect(runs).toEqual([{ top: 40, height: 10, kind: "del" }]);
  });

  it("CRL-FR-FAQI: no changed element gives no run", () => {
    expect(collectRuns(scroller(0, 0), [])).toEqual([]);
  });
});

describe("toRulerMarks (CRL-FR-DCWR, CRL-FR-VKKC)", () => {
  it("CRL-FR-DCWR: a run's place is its fraction of the scroll height on the track", () => {
    const [mark] = toRulerMarks([{ top: 500, height: 100, kind: "add" }], 1000, 200);
    expect(mark).toMatchObject({ top: 100, height: 20, kind: "add", contentTop: 500 });
  });

  it("CRL-FR-VKKC: a one-row change in a long document is still a visible mark", () => {
    const [mark] = toRulerMarks([{ top: 5000, height: 10, kind: "del" }], 100000, 400);
    expect(mark.height).toBe(MIN_MARK_PX);
  });

  it("CRL-FR-VKKC: a mark at the very end stays on the track", () => {
    const [mark] = toRulerMarks([{ top: 999, height: 1, kind: "add" }], 1000, 200);
    expect(mark.top + mark.height).toBeLessThanOrEqual(200);
  });

  it("CRL-FR-DCWR: runs that touch on the track are one mark; a run with an id stays its own", () => {
    // Three paragraphs with 20 px margins between them, in 10000 px of content
    // on a 100 px track: the gaps are a fifth of a pixel there.
    const marks = toRulerMarks(
      [
        { top: 1000, height: 100, kind: "add" },
        { top: 1120, height: 100, kind: "add" },
        { top: 1240, height: 100, kind: "add" },
        { top: 1360, height: 100, kind: "del" },
        { top: 1480, height: 100, kind: "del", id: "h" },
        { top: 5000, height: 100, kind: "del" },
      ],
      10000,
      100,
    );
    expect(marks.map((m) => [m.kind, m.top, m.height, m.id])).toEqual([
      ["add", 10, 5.4, undefined],
      ["del", 13.6, 3, undefined],
      ["del", 14.8, 3, "h"],
      ["del", 50, 3, undefined],
    ]);
  });

  it("CRL-FR-DCWR: content with no height places every mark at the top", () => {
    const [mark] = toRulerMarks([{ top: 40, height: 10, kind: "add", id: "x" }], 0, 200);
    expect(mark).toMatchObject({ top: 0, height: MIN_MARK_PX, id: "x" });
  });
});

describe("bandFor (CRL-FR-FBFM)", () => {
  it("CRL-FR-FBFM: the band is the visible part, on the track", () => {
    expect(bandFor(250, 250, 1000, 400)).toEqual({ top: 100, height: 100 });
  });

  it("CRL-FR-FBFM: content shorter than the scroller fills the track", () => {
    expect(bandFor(0, 400, 300, 400)).toEqual({ top: 0, height: 400 });
  });

  it("CRL-FR-FBFM: nothing to show gives no band", () => {
    expect(bandFor(0, 0, 0, 0)).toEqual({ top: 0, height: 0 });
  });
});

describe("scroll targets (CRL-FR-BISG, CRL-FR-FKPQ)", () => {
  it("CRL-FR-BISG: the clicked place goes to the middle of the visible part", () => {
    // Half way down a 200 px track is 500 px of 1000; the view is 200 px tall.
    expect(scrollTargetFor(100, 200, 1000, 200)).toBe(400);
  });

  it("CRL-FR-BISG: the scroll stops at the start and at the end", () => {
    expect(scrollTargetFor(0, 200, 1000, 200)).toBe(0);
    expect(scrollTargetFor(200, 200, 1000, 200)).toBe(800);
    expect(scrollTargetFor(50, 0, 1000, 200)).toBe(0);
  });

  it("CRL-FR-FKPQ: a mark scrolls to its run with headroom, clamped", () => {
    expect(markScrollTarget(500, 1000, 200)).toBe(500 - MARK_HEADROOM_PX);
    expect(markScrollTarget(10, 1000, 200)).toBe(0);
    expect(markScrollTarget(990, 1000, 200)).toBe(800);
  });
});

describe("collecting changed elements", () => {
  it("CRL-FR-DCWR: reads the outermost marked element alone", () => {
    const root = document.createElement("div");
    root.innerHTML =
      '<div data-change="mod" id="row"><div data-change="del"></div><div data-change="add"></div></div>' +
      '<div data-change="add" id="line"></div><div data-change="nonsense"></div><div></div>';
    const found = collectMarkedElements(root);
    expect(found.map((f) => [f.element.id, f.kind])).toEqual([
      ["row", "mod"],
      ["line", "add"],
    ]);
  });

  it("CRL-FR-DCWR: groups the parts of a hunk and reads its kind from its classes", () => {
    const root = document.createElement("div");
    root.innerHTML =
      '<span class="hunk hunk--del" data-hunk="r"></span><div class="hunk hunk--add" data-hunk="r"></div>' +
      '<div class="hunk hunk--add" data-hunk="a"></div>' +
      '<div class="hunk hunk--del-foot" data-hunk="d"></div>' +
      '<div class="hunk hunk--diagram" data-hunk="g"></div>';
    const found = collectHunkElements(root, "data-hunk");
    expect(found.map((f) => [f.id, f.kind])).toEqual([
      ["r", "mod"],
      ["r", "mod"],
      ["a", "add"],
      ["d", "del"],
      ["g", "mod"],
    ]);
  });

  it("OCW-FR-ZOQJ, CRL-FR-CIIN: a part that names its kind is read by that name", () => {
    const root = document.createElement("div");
    root.innerHTML =
      '<div class="hunk hunk--add hunk--diagram" data-hunk="g" data-hunk-kind="replace"></div>' +
      '<div class="hunk hunk--add hunk--diagram" data-hunk="n" data-hunk-kind="add"></div>';
    expect(collectHunkElements(root, "data-hunk").map((f) => f.kind)).toEqual(["mod", "add"]);
  });

  it("DCR-FR-BQNL: the kind a surface names wins over the classes", () => {
    const root = document.createElement("div");
    root.innerHTML = '<div class="hunk hunk--add" data-hunk="a"></div>';
    const found = collectHunkElements(root, "data-hunk", new Map([["a", "mod"]]));
    expect(found[0].kind).toBe("mod");
  });

  it("CRL-FR-CIIN: a pair is added, removed, or changed by the sides it has", () => {
    expect(pairChange({ changed: false, old: "a", new: "b" })).toBeNull();
    expect(pairChange({ changed: true, old: "a", new: "b" })).toBe("mod");
    expect(pairChange({ changed: true, old: null, new: "b" })).toBe("add");
    expect(pairChange({ changed: true, old: "a", new: null })).toBe("del");
    expect(changeProps(null)).toEqual({});
    expect(changeProps("add")).toEqual({ "data-change": "add" });
  });
});
