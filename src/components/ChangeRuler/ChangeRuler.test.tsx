/**
 * The change ruler (`../../../specifications/ui/CRL-change-ruler.md`).
 *
 * jsdom has no layout, so every box here comes from `data-*` attributes: an
 * element's viewport top and height, and a scroller's scroll and client
 * heights. Animation frames are queued and run by the test.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useRef } from "react";

const logWarn = vi.fn();
vi.mock("../../logging", () => ({
  logWarn: (...args: unknown[]) => logWarn(...args),
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logError: vi.fn(),
}));

import { ChangeRuler, collectHunkElements, collectMarkedElements, type RulerControl } from "./index";
import type { ChangeElement } from "./measure";

let frames: Array<FrameRequestCallback | null> = [];
const cancelled: number[] = [];
const originalRect = HTMLElement.prototype.getBoundingClientRect;
const originalSizes = {
  scrollHeight: Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollHeight"),
  clientHeight: Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientHeight"),
};

function num(el: HTMLElement, key: string): number {
  return Number(el.dataset[key] ?? 0);
}

beforeEach(() => {
  frames = [];
  cancelled.length = 0;
  logWarn.mockReset();
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    frames.push(cb);
    return frames.length;
  });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => {
    cancelled.push(id);
    frames[id - 1] = null;
  });
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    const top = num(this, "top");
    const height = num(this, "h");
    return { top, height, bottom: top + height, left: 0, right: 0, width: 0, x: 0, y: top } as DOMRect;
  };
  for (const [prop, key] of [
    ["scrollHeight", "sh"],
    ["clientHeight", "ch"],
  ] as const) {
    Object.defineProperty(HTMLElement.prototype, prop, {
      configurable: true,
      get(this: HTMLElement) {
        return num(this, key);
      },
    });
  }
});

afterEach(() => {
  cleanup();
  HTMLElement.prototype.getBoundingClientRect = originalRect;
  for (const [prop, original] of Object.entries(originalSizes)) {
    if (original) Object.defineProperty(HTMLElement.prototype, prop, original);
    else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[prop];
  }
  vi.unstubAllGlobals();
});

/** Runs every queued animation frame, after the observers have reported. */
async function flushFrames() {
  await act(async () => {
    await Promise.resolve();
  });
  await act(async () => {
    const queued = frames;
    frames = [];
    for (const cb of queued) cb?.(0);
  });
}

/** A scroller with a writable offset and a spy for `scrollTo`. */
function prepare(el: HTMLElement | null) {
  if (!el || "scrollToSpy" in el) return;
  let offset = 0;
  Object.defineProperty(el, "scrollTop", {
    configurable: true,
    get: () => offset,
    set: (v: number) => {
      offset = v;
    },
  });
  const spy = vi.fn((opts: ScrollToOptions) => {
    offset = opts.top ?? 0;
  });
  Object.assign(el, { scrollTo: spy, scrollToSpy: spy });
}

function Harness({
  rows,
  controls,
  onSelect,
  collect = collectMarkedElements,
  inner = false,
  short = false,
  hunks = [],
}: {
  /** [top, height, kind] of each changed row, in viewport pixels. */
  rows: Array<[number, number, string]>;
  controls?: RulerControl[];
  onSelect?: (id: string) => void;
  collect?: (scroller: HTMLElement) => ChangeElement[];
  /** CRL-FR-HNFO: the element that scrolls is inside the one beside the ruler. */
  inner?: boolean;
  /** The content is no taller than the scroller. */
  short?: boolean;
  /** [top, height, id, classes] of each drawn hunk part. */
  hunks?: Array<[number, number, string, string]>;
}) {
  const ref = useRef<HTMLDivElement | null>(null);
  const content = [
    ...rows.map(([top, h, kind], i) => (
      <div key={`r${i}`} data-top={top} data-h={h} data-change={kind} />
    )),
    ...hunks.map(([top, h, id, className], i) => (
      <div key={`h${i}`} data-top={top} data-h={h} data-hunk={id} className={className} />
    )),
  ];
  return (
    <div data-testid="row" style={{ display: "flex" }}>
      {inner ? (
        <div data-testid="outer" data-top={0} data-h={500}>
          <div data-testid="heading" />
          <div
            data-testid="scroller"
            ref={(el) => {
              ref.current = el;
              prepare(el);
            }}
            data-top={40}
            data-h={400}
            data-sh={2000}
            data-ch={400}
          >
            {content}
          </div>
        </div>
      ) : (
        <div
          data-testid="scroller"
          ref={(el) => {
            ref.current = el;
            prepare(el);
          }}
          data-top={10}
          data-h={200}
          data-sh={short ? 200 : 1000}
          data-ch={200}
        >
          {content}
        </div>
      )}
      <ChangeRuler
        getScroller={() => ref.current}
        collect={collect}
        controls={controls}
        onSelect={onSelect}
        label="Changes"
      />
    </div>
  );
}

function scroller(): HTMLElement & { scrollToSpy: ReturnType<typeof vi.fn> } {
  return screen.getByTestId("scroller") as HTMLElement & { scrollToSpy: ReturnType<typeof vi.fn> };
}

function marks(): HTMLElement[] {
  return [...screen.getByTestId("change-ruler").querySelectorAll<HTMLElement>(".change-ruler__mark")];
}

function track(): HTMLElement {
  return screen.getByTestId("change-ruler").querySelector<HTMLElement>(".change-ruler__track")!;
}

describe("ChangeRuler", () => {
  it("CRL-FR-AYPU: stands beside the scroller, not in it, over the scroller's visible part", () => {
    render(<Harness rows={[[110, 50, "add"]]} />);
    const ruler = screen.getByTestId("change-ruler");
    expect(scroller().contains(ruler)).toBe(false);
    expect(ruler.parentElement).toBe(screen.getByTestId("row"));
    // Right of the scroller, so right of its scrollbar.
    expect(scroller().nextElementSibling).toBe(ruler);
    expect(track().style.top).toBe("10px");
    expect(track().style.height).toBe("200px");
  });

  it("CRL-FR-DCWR, CRL-FR-CIIN: one mark per run, by place and kind", () => {
    // Content pixels: rows at 100..150 (add), 150..200 (add), 500..600 (del),
    // and 800..900 (mod); the track is 200 px for 1000 px of content.
    render(
      <Harness
        rows={[
          [110, 50, "add"],
          [160, 50, "add"],
          [510, 100, "del"],
          [810, 100, "mod"],
        ]}
      />,
    );
    const found = marks().map((m) => [m.dataset.kind, m.style.top, m.style.height]);
    expect(found).toEqual([
      ["add", "20px", "20px"],
      ["del", "100px", "20px"],
      ["mod", "160px", "20px"],
    ]);
  });

  it("CRL-FR-VKKC: a run of one short row is still a visible mark", () => {
    render(<Harness rows={[[110, 1, "add"]]} />);
    expect(marks()[0].style.height).toBe("3px");
  });

  it("CRL-FR-FBFM: the band shows the visible part and follows a scroll", async () => {
    render(<Harness rows={[[110, 10, "add"]]} />);
    // Settle the measurement the ruler asks for when it first shows.
    await flushFrames();
    const band = screen.getByTestId("change-ruler-band");
    expect(band.style.top).toBe("0px");
    expect(band.style.height).toBe("40px");
    act(() => {
      scroller().scrollTop = 500;
      fireEvent.scroll(scroller());
    });
    expect(screen.getByTestId("change-ruler-band").style.top).toBe("100px");
    // A scroll measures nothing: no frame is asked for, also after the
    // observers have reported.
    await act(async () => {
      await Promise.resolve();
    });
    expect(frames).toHaveLength(0);
  });

  it("CRL-FR-BISG: a click on the ruler puts that place in the middle of the view", () => {
    render(<Harness rows={[[110, 10, "add"]]} />);
    // 100 px down a 200 px track is 500 px of the content; the view is 200 px.
    fireEvent.click(track(), { clientY: 100 });
    expect(scroller().scrollToSpy).toHaveBeenLastCalledWith({ top: 400 });
    fireEvent.click(track(), { clientY: 0 });
    expect(scroller().scrollToSpy).toHaveBeenLastCalledWith({ top: 0 });
    fireEvent.click(track(), { clientY: 200 });
    expect(scroller().scrollToSpy).toHaveBeenLastCalledWith({ top: 800 });
  });

  it("CRL-FR-FKPQ: a click on a mark scrolls to the start of its run, with headroom", () => {
    render(<Harness rows={[[510, 20, "del"]]} />);
    fireEvent.click(marks()[0], { clientY: 3 });
    expect(scroller().scrollToSpy).toHaveBeenLastCalledWith({ top: 500 - 96 });
  });

  it("CRL-FR-JYVP: measures again on the next frame after the content changes", async () => {
    const { rerender } = render(<Harness rows={[[110, 10, "add"]]} />);
    expect(marks()).toHaveLength(1);
    // No measurement is pending, so only the observer can ask for the next one.
    await flushFrames();
    expect(frames).toHaveLength(0);
    rerender(
      <Harness
        rows={[
          [110, 10, "add"],
          [610, 10, "del"],
        ]}
      />,
    );
    expect(marks()).toHaveLength(1);
    await act(async () => {
      await Promise.resolve();
    });
    expect(frames.filter(Boolean)).toHaveLength(1);
    await flushFrames();
    expect(marks().map((m) => m.dataset.kind)).toEqual(["add", "del"]);
  });

  it("CRL-FR-JYVP: a change of a row's attributes measures again", async () => {
    render(<Harness rows={[[110, 10, "add"]]} />);
    await flushFrames();
    act(() => {
      scroller().firstElementChild!.setAttribute("data-change", "del");
    });
    await flushFrames();
    expect(marks().map((m) => m.dataset.kind)).toEqual(["del"]);
    act(() => {
      scroller().firstElementChild!.setAttribute("style", "margin-top: 1px");
    });
    await act(async () => {
      await Promise.resolve();
    });
    expect(frames.filter(Boolean)).toHaveLength(1);
  });

  it("CRL-FR-JYVP: a change of the scroller's size measures again", async () => {
    const observers: Array<{ cb: () => void; targets: Element[] }> = [];
    vi.stubGlobal(
      "ResizeObserver",
      class {
        targets: Element[] = [];
        constructor(cb: () => void) {
          observers.push({ cb, targets: this.targets });
        }
        observe(el: Element) {
          this.targets.push(el);
        }
        disconnect() {
          this.targets.length = 0;
        }
      },
    );
    render(<Harness rows={[[110, 10, "add"]]} />);
    await flushFrames();
    const [observer] = observers;
    expect(observer.targets).toContain(scroller());
    expect(observer.targets).toContain(scroller().firstElementChild);
    scroller().dataset.ch = "100";
    act(() => observer.cb());
    expect(frames.filter(Boolean)).toHaveLength(1);
    await flushFrames();
    expect(track().style.height).toBe("100px");
  });
  it("CRL-FR-JYVP: a change to the ruler's own marks does not measure again", async () => {
    render(<Harness rows={[[110, 10, "add"]]} />);
    await flushFrames();
    act(() => {
      marks()[0].setAttribute("class", "change-ruler__mark x");
    });
    await act(async () => {
      await Promise.resolve();
    });
    expect(frames).toHaveLength(0);
  });

  it("CRL-FR-JYVP: an unmount cancels a measurement that has not run", async () => {
    const { rerender, unmount } = render(<Harness rows={[[110, 10, "add"]]} />);
    rerender(<Harness rows={[[110, 10, "del"]]} />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(frames.filter(Boolean)).toHaveLength(1);
    unmount();
    expect(cancelled).toHaveLength(1);
  });

  it("CRL-FR-FAQI: no change, no ruler", () => {
    render(<Harness rows={[]} />);
    const ruler = screen.getByTestId("change-ruler");
    expect(ruler).toHaveAttribute("data-empty", "true");
    expect(marks()).toHaveLength(0);
  });

  it("CRL-FR-FAQI, CRL-FR-JYVP: the ruler shows when the first change appears", async () => {
    const { rerender } = render(<Harness rows={[]} />);
    rerender(<Harness rows={[[110, 10, "add"]]} />);
    await flushFrames();
    expect(screen.getByTestId("change-ruler")).not.toHaveAttribute("data-empty");
    expect(marks()).toHaveLength(1);
  });

  it("CRL-FR-YKXT: in pointer form the ruler is hidden from assistive technology", () => {
    render(<Harness rows={[[110, 10, "add"]]} />);
    const ruler = screen.getByTestId("change-ruler");
    expect(ruler).toHaveAttribute("aria-hidden", "true");
    expect(ruler.querySelector("button, [tabindex]")).toBeNull();
  });

  it("CRL-FR-YKXT, CRL-FR-FKPQ: in control form each mark is a named button with the surface's action", () => {
    const onSelect = vi.fn();
    render(
      <Harness
        rows={[]}
        controls={[
          { id: "a", kind: "add", label: "Insertion 1 of 2", focused: true, lost: false, fallback: 0 },
          { id: "b", kind: "del", label: "Deletion 2 of 2", focused: false, lost: true, fallback: 0.5 },
        ]}
        onSelect={onSelect}
      />,
    );
    const group = screen.getByRole("group", { name: "Changes" });
    const buttons = within(group).getAllByRole("button");
    expect(buttons.map((b) => b.getAttribute("aria-label"))).toEqual([
      "Insertion 1 of 2",
      "Deletion 2 of 2",
    ]);
    expect(buttons[0]).toHaveAttribute("aria-current", "true");
    expect(buttons[0].style.top).toBe("0px");
    expect(buttons[1]).toHaveAttribute("data-lost", "true");
    // A change the surface draws no element for is placed by its fraction.
    expect(buttons[1].style.top).toBe("100px");
    fireEvent.click(buttons[1]);
    expect(onSelect).toHaveBeenCalledWith("b");
    expect(scroller().scrollToSpy).not.toHaveBeenCalled();
  });

  it("CRL-FR-DCWR, DCR-FR-BQNL: a control mark is placed at the hunk the surface draws, one mark for all its parts", () => {
    render(
      <Harness
        rows={[]}
        hunks={[
          [210, 10, "h1", "hunk hunk--del"],
          [230, 30, "h1", "hunk hunk--add"],
        ]}
        collect={(s) => collectHunkElements(s, "data-hunk")}
        controls={[
          { id: "h1", kind: "mod", label: "Edit 1 of 2", focused: false, lost: false, fallback: 0.9 },
          { id: "h2", kind: "add", label: "Insertion 2 of 2", focused: false, lost: false, fallback: 0.5 },
        ]}
      />,
    );
    const buttons = within(screen.getByRole("group", { name: "Changes" })).getAllByRole("button");
    expect(buttons).toHaveLength(2);
    // h1 is drawn at 200..250 of 1000 px of content, on a 200 px track.
    expect(buttons[0].style.top).toBe("40px");
    expect(buttons[0].style.height).toBe("10px");
    // h2 is not drawn, so it takes its place in the document.
    expect(buttons[1].style.top).toBe("100px");
  });

  it("CRL-FR-VKKC, DCR-FR-BQNL: a control mark at the very end stays on the track", () => {
    render(
      <Harness
        rows={[]}
        controls={[
          { id: "z", kind: "del", label: "Last", focused: true, lost: false, fallback: 1 },
        ]}
      />,
    );
    const [mark] = within(screen.getByRole("group", { name: "Changes" })).getAllByRole("button");
    // The track is 200 px and a focused control mark is drawn 10 px tall.
    expect(mark.style.top).toBe("190px");
  });

  it("CRL-FR-FBFM: content that fits the scroller shows a band over the whole track", () => {
    render(<Harness rows={[[110, 10, "add"]]} short />);
    const band = screen.getByTestId("change-ruler-band");
    expect(band.style.top).toBe("0px");
    expect(band.style.height).toBe("200px");
  });

  it("CRL-FR-HNFO: measures the inner element that scrolls, and takes its height", () => {
    render(<Harness rows={[[440, 100, "add"]]} inner />);
    expect(track().style.top).toBe("40px");
    expect(track().style.height).toBe("400px");
    // 400..500 of 2000 px of content on a 400 px track.
    expect(marks()[0].style.top).toBe("80px");
    expect(marks()[0].style.height).toBe("20px");
    // A click scrolls the inner element, the one the ruler measures.
    fireEvent.click(track(), { clientY: 200 });
    expect(scroller().scrollToSpy).toHaveBeenLastCalledWith({ top: 800 });
  });

  it("CRL-FR-JYVP: a measurement that fails is logged once and draws nothing", async () => {
    const collect = vi.fn(() => {
      throw new Error("boom");
    });
    const { rerender } = render(<Harness rows={[[110, 10, "add"]]} collect={collect} />);
    rerender(<Harness rows={[[110, 10, "del"]]} collect={collect} />);
    await flushFrames();
    expect(collect.mock.calls.length).toBeGreaterThanOrEqual(2);
    expect(logWarn).toHaveBeenCalledTimes(1);
    expect(marks()).toHaveLength(0);
  });
});
