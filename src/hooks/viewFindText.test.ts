// @vitest-environment jsdom
/**
 * EFR-FR-NGUE: the text a read-only view shows, read from its DOM
 * (`../../specifications/ui/EFR-editor-find-replace.md`).
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { rangeOf, readViewText, revealRange } from "./viewFindText";

/** A view's container, attached to the document as a mounted view is. */
function host(html: string): HTMLElement {
  const root = document.createElement("div");
  root.innerHTML = html;
  document.body.appendChild(root);
  return root;
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("readViewText (EFR-FR-NGUE)", () => {
  it("EFR-FR-NGUE: joins the text of two blocks with a line break and keeps inline text together", () => {
    const root = host("<p>Hello <strong>bold</strong> world</p><p>Second</p>");
    expect(readViewText(root).text).toBe("Hello bold world\nSecond");
  });

  it("EFR-FR-NGUE: leaves out hidden chrome, the find band itself, and a selector the view names", () => {
    const root = host(
      '<div data-view-find-skip><input value="x">band</div>' +
        '<span aria-hidden="true">decor</span>' +
        '<div class="row"><span class="gutter">12</span><span>code</span></div>',
    );
    expect(readViewText(root).text).toBe("12code");
    expect(readViewText(root, ".gutter").text).toBe("code");
    expect(readViewText(root).text).not.toContain("decor");
    expect(readViewText(root).text).not.toContain("band");
  });

  it("EFR-FR-NGUE: leaves out the labels of controls and the text of form fields", () => {
    const root = host(
      "<p>kept text</p>" +
        '<div role="toolbar"><span>Accept</span></div>' +
        "<button>Discuss</button><textarea>draft text</textarea>",
    );
    expect(readViewText(root).text).toBe("kept text");
  });

  it("EFR-FR-NGUE: keeps the line breaks of a source view", () => {
    const root = host("<pre>line one\nline two</pre>");
    expect(readViewText(root).text).toBe("line one\nline two");
  });
});

describe("rangeOf (EFR-FR-NBQV)", () => {
  it("EFR-FR-NBQV: maps a match inside one text node back to that node", () => {
    const root = host("<p>alpha beta</p>");
    const index = readViewText(root);
    const range = rangeOf(index, 6, 10)!;
    expect(range.toString()).toBe("beta");
  });

  it("EFR-FR-NBQV: maps a match across inline elements to one range", () => {
    const root = host("<p>al<em>ph</em>a</p>");
    const index = readViewText(root);
    expect(rangeOf(index, 0, 5)!.toString()).toBe("alpha");
  });

  it("EFR-FR-LJZV: returns null once the text left the DOM", () => {
    const root = host("<p>alpha</p>");
    const index = readViewText(root);
    root.innerHTML = "<p>other</p>";
    expect(rangeOf(index, 0, 5)).toBeNull();
  });
});

describe("revealRange (EFR-FR-NBQV)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  /** A scroller 100 px tall at the top of the view, with a settable offset. */
  function scroller(): { el: HTMLElement; top: () => number } {
    const el = host("<pre>first line\nfar line</pre>");
    el.style.overflowY = "auto";
    let top = 0;
    Object.defineProperty(el, "scrollTop", {
      get: () => top,
      set: (v: number) => {
        top = v;
      },
    });
    vi.spyOn(el, "getBoundingClientRect").mockReturnValue(
      { top: 0, bottom: 100, height: 100, left: 0, right: 100, width: 100 } as DOMRect,
    );
    return { el, top: () => top };
  }

  function rangeIn(el: HTMLElement, rect: Partial<DOMRect>): Range {
    const range = rangeOf(readViewText(el), 11, 19)!;
    range.getBoundingClientRect = () => ({ left: 0, right: 10, width: 10, ...rect }) as DOMRect;
    return range;
  }

  it("EFR-FR-NBQV: scrolls by the match's own rectangle, so a match deep in one tall source page comes into view", () => {
    const { el, top } = scroller();
    const pre = el.querySelector("pre")!;
    const intoView = vi.fn();
    pre.scrollIntoView = intoView;

    revealRange(rangeIn(el, { top: 500, bottom: 510, height: 10 }));
    // The match is centred: 500 - 0 - (100 - 10) / 2.
    expect(top()).toBe(455);
    expect(intoView).not.toHaveBeenCalled();
  });

  it("EFR-FR-NBQV: a match already in view scrolls nothing", () => {
    const { el, top } = scroller();
    revealRange(rangeIn(el, { top: 40, bottom: 50, height: 10 }));
    expect(top()).toBe(0);
  });
});
