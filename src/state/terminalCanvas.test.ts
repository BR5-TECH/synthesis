// @vitest-environment jsdom
// The text size of a terminal over pixel ratio changes, a lost canvas state, and a discarded drawing surface
// (`TRM-terminals.md` TRM-FR-KZPU, TRM-FR-LXHQ, TRM-FR-LNOZ).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Terminal } from "ghostty-web";
import { canvasRepairNeeded, keepCanvasScale, resetTerminalCanvasForTest, type CanvasKeeper } from "./terminalCanvas";
import { FakeRenderer } from "../test/ghosttyMock";
import { logDebug, logInfo, logWarn } from "../logging";

vi.mock("../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

const SIZE = { cols: 80, rows: 24 };

const ORIGINAL_RATIO = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");

function setRatio(ratio: number) {
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: ratio });
}

function restoreRatio() {
  if (ORIGINAL_RATIO) Object.defineProperty(window, "devicePixelRatio", ORIGINAL_RATIO);
  else delete (window as { devicePixelRatio?: number }).devicePixelRatio;
}

/** A renderer at the pixel ratio of the window, after its first frame, with the patch. */
function patched() {
  const renderer = new FakeRenderer("#000000");
  const term = { renderer } as unknown as Pick<Terminal, "renderer">;
  expect(keepCanvasScale(term, "t1")).not.toBeNull();
  renderer.frame(SIZE);
  renderer.resized.length = 0;
  renderer.rendered.length = 0;
  renderer.drawnAt.length = 0;
  vi.mocked(logInfo).mockClear();
  return renderer;
}

const sizeOf = (renderer: FakeRenderer) => ({ width: renderer.canvas.width, height: renderer.canvas.height });

const repairs = () => vi.mocked(logInfo).mock.calls.filter((c) => c[1] === "terminal canvas repaired");

describe("keepCanvasScale", () => {
  beforeEach(() => {
    vi.mocked(logInfo).mockClear();
    vi.mocked(logWarn).mockClear();
    resetTerminalCanvasForTest();
    setRatio(2);
  });
  afterEach(restoreRatio);

  it("TRM-FR-KZPU: a frame with a correct canvas passes through, with no resize and no record", () => {
    const renderer = patched();
    renderer.frame(SIZE);
    expect(renderer.resized).toEqual([]);
    expect(renderer.rendered).toEqual([false]);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(repairs()).toEqual([]);
  });

  it("TRM-FR-KZPU: a drawing surface that the WebView discarded draws at the scale again on the next frame", () => {
    const renderer = patched();
    renderer.ctx.discardSurface();
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    renderer.frame(SIZE);
    expect(renderer.drawnAt).toEqual([{ a: 2, d: 2 }]);
    expect(renderer.resized).toEqual([]);
    expect(repairs()).toEqual([]);
  });

  it("TRM-FR-KZPU: each frame sets the scale, also with no window event", () => {
    const renderer = patched();
    for (let i = 0; i < 3; i++) {
      renderer.ctx.drawScale = { a: 1, d: 1 };
      renderer.frame(SIZE);
    }
    expect(renderer.drawnAt).toEqual([{ a: 2, d: 2 }, { a: 2, d: 2 }, { a: 2, d: 2 }]);
    expect(renderer.rendered).toEqual([false, false, false]);
  });

  it("TRM-FR-KZPU, TRM-FR-LNOZ: a lost canvas state gets its scale back on the next frame, with a full redraw and one INFO", () => {
    const renderer = patched();
    renderer.ctx.resetTransform();
    renderer.frame(SIZE);
    expect(renderer.resized).toEqual([SIZE]);
    expect(renderer.rendered).toEqual([true]);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(repairs()).toEqual([[["frontend"], "terminal canvas repaired", { terminalId: "t1", reason: "state_lost", ratio: 2 }]]);
    renderer.frame(SIZE);
    expect(renderer.resized).toEqual([SIZE]);
    expect(renderer.rendered).toEqual([true, false]);
    expect(repairs()).toHaveLength(1);
  });

  it("TRM-FR-KZPU, TRM-FR-LNOZ: a second loss after a correct frame is repaired again, with its own INFO", () => {
    const renderer = patched();
    renderer.ctx.resetTransform();
    renderer.frame(SIZE);
    renderer.frame(SIZE);
    renderer.ctx.resetTransform();
    renderer.frame(SIZE);
    expect(renderer.resized).toEqual([SIZE, SIZE]);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(repairs()).toHaveLength(2);
  });

  it("TRM-FR-LNOZ: a loss that stays over many frames is repaired on each frame and gives one INFO", () => {
    const renderer = patched();
    for (let i = 0; i < 3; i++) {
      renderer.ctx.resetTransform();
      renderer.frame(SIZE);
    }
    expect(renderer.resized).toHaveLength(3);
    expect(repairs()).toHaveLength(1);
  });

  it("TRM-FR-KZPU: a canvas that the library resizes in this frame is not a lost state", () => {
    const renderer = patched();
    // As `Terminal.resize()`: the canvas is set to one pixel for each CSS pixel, which resets the transform.
    renderer.canvas.width = 100 * renderer.metrics.width;
    renderer.canvas.height = 24 * renderer.metrics.height;
    expect(renderer.ctx.getTransform()).toEqual({ a: 1, d: 1 });
    renderer.frame({ cols: 100, rows: 24 });
    expect(renderer.resized).toEqual([{ cols: 100, rows: 24 }]);
    expect(renderer.rendered).toEqual([true]);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(renderer.ctx.drawScale).toEqual({ a: 2, d: 2 });
    expect(repairs()).toEqual([]);
  });

  it("TRM-FR-KZPU: a canvas whose height alone does not agree with the pixel ratio is not a lost state", () => {
    const renderer = patched();
    renderer.frame({ cols: 80, rows: 30 });
    expect(renderer.resized).toEqual([{ cols: 80, rows: 30 }]);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(repairs()).toEqual([]);
  });

  it("TRM-FR-KZPU, TRM-FR-LNOZ: a pixel ratio change and a lost state in one frame give one repair at the new ratio", () => {
    const renderer = patched();
    setRatio(1);
    renderer.ctx.resetTransform();
    renderer.frame(SIZE);
    expect(sizeOf(renderer)).toEqual({ width: 80 * 8, height: 24 * 16 });
    expect(renderer.ctx.getTransform()).toEqual({ a: 1, d: 1 });
    expect(repairs().map((c) => (c[2] as { reason: string }).reason)).toEqual(["pixel_ratio"]);
  });

  it("TRM-FR-LNOZ: frames that need a repair for a new reason give a new INFO", () => {
    const renderer = patched();
    renderer.ctx.resetTransform();
    renderer.frame(SIZE);
    setRatio(3);
    renderer.frame(SIZE);
    expect(renderer.ctx.getTransform()).toEqual({ a: 3, d: 3 });
    expect(repairs().map((c) => (c[2] as { reason: string }).reason)).toEqual(["state_lost", "pixel_ratio"]);
  });

  it("TRM-FR-KZPU: a frame that the caller forces stays forced when it needs no repair", () => {
    const renderer = patched();
    renderer.render?.({ getDimensions: () => SIZE }, true);
    expect(renderer.rendered).toEqual([true]);
    expect(renderer.resized).toEqual([]);
  });

  it("TRM-FR-KZPU, TRM-FR-LNOZ: a lower pixel ratio applies on the next frame, with one INFO", () => {
    const renderer = patched();
    setRatio(1);
    renderer.frame(SIZE);
    expect(renderer.devicePixelRatio).toBe(1);
    expect(sizeOf(renderer)).toEqual({ width: 80 * 8, height: 24 * 16 });
    expect(renderer.ctx.getTransform()).toEqual({ a: 1, d: 1 });
    expect(renderer.rendered).toEqual([true]);
    expect(repairs()).toEqual([[["frontend"], "terminal canvas repaired", { terminalId: "t1", reason: "pixel_ratio", ratio: 1 }]]);
    renderer.frame(SIZE);
    expect(repairs()).toHaveLength(1);
  });

  it("TRM-FR-KZPU: a higher pixel ratio applies on the next frame", () => {
    setRatio(1);
    const renderer = patched();
    setRatio(2);
    renderer.frame(SIZE);
    expect(sizeOf(renderer)).toEqual({ width: 80 * 8 * 2, height: 24 * 16 * 2 });
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(repairs()[0][2]).toEqual({ terminalId: "t1", reason: "pixel_ratio", ratio: 2 });
  });

  it("TRM-FR-KZPU: a pixel ratio that the window does not give counts as 1", () => {
    const renderer = patched();
    setRatio(Number.NaN);
    renderer.frame(SIZE);
    expect(renderer.devicePixelRatio).toBe(1);
    expect(renderer.ctx.getTransform()).toEqual({ a: 1, d: 1 });
  });

  it("TRM-FR-KZPU: the other arguments of a frame reach the library unchanged", () => {
    const renderer = patched();
    const calls: unknown[][] = [];
    const term = { renderer: { ...renderer, render: (...args: unknown[]) => calls.push(args), resize: () => {} } };
    keepCanvasScale(term as unknown as Pick<Terminal, "renderer">, "t2");
    const buffer = { getDimensions: () => SIZE };
    (term.renderer.render as (...args: unknown[]) => void)(buffer, false, 7, "scrollback", 0.5);
    expect(calls).toEqual([[buffer, false, 7, "scrollback", 0.5]]);
  });

  it("TRM-FR-LNOZ: a library with no renderer, or with no render or resize, gives one WARN where asked and is not patched", () => {
    const render = () => {};
    const resize = () => {};
    const renderOnly = { render };
    const resizeOnly = { resize };
    expect(keepCanvasScale({ renderer: undefined } as unknown as Pick<Terminal, "renderer">, "t1")).toBeNull();
    expect(keepCanvasScale({ renderer: renderOnly } as unknown as Pick<Terminal, "renderer">, "t2")).toBeNull();
    expect(keepCanvasScale({ renderer: resizeOnly } as unknown as Pick<Terminal, "renderer">, "t3", false)).toBeNull();
    expect(renderOnly.render).toBe(render);
    expect(resizeOnly).toEqual({ resize });
    expect(vi.mocked(logWarn).mock.calls).toEqual([
      [["frontend"], "terminal canvas scale not kept", { terminalId: "t1", reason: "no_renderer_hook" }],
      [["frontend"], "terminal canvas scale not kept", { terminalId: "t2", reason: "no_renderer_hook" }],
    ]);
  });
});

describe("canvasRepairNeeded", () => {
  const renderer = (transform: { a: number; d: number } | null) => ({
    devicePixelRatio: 2,
    metrics: { width: 8, height: 16 },
    canvas: { width: 80 * 8 * 2, height: 24 * 16 * 2 },
    ctx: transform ? { getTransform: () => transform } : {},
  });
  const buffer = { getDimensions: () => SIZE };

  it("TRM-FR-KZPU: a scale within the tolerance of the pixel ratio needs no repair", () => {
    expect(canvasRepairNeeded(renderer({ a: 2.0004, d: 1.9996 }), buffer, 2)).toBeNull();
    expect(canvasRepairNeeded(renderer({ a: 2, d: 1 }), buffer, 2)).toBe("state_lost");
  });

  it("TRM-FR-KZPU: a renderer or a buffer that gives no transform, size, or metrics needs no repair", () => {
    expect(canvasRepairNeeded(renderer(null), buffer, 2)).toBeNull();
    expect(canvasRepairNeeded(renderer({ a: 1, d: 1 }), {}, 2)).toBeNull();
    expect(canvasRepairNeeded({ ...renderer({ a: 1, d: 1 }), metrics: undefined }, buffer, 2)).toBeNull();
    expect(canvasRepairNeeded({ ...renderer({ a: 1, d: 1 }), canvas: undefined }, buffer, 2)).toBeNull();
  });
});

const ORIGINAL_VISIBILITY = Object.getOwnPropertyDescriptor(document, "visibilityState");

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
}

function restoreVisibility() {
  if (ORIGINAL_VISIBILITY) Object.defineProperty(document, "visibilityState", ORIGINAL_VISIBILITY);
  else delete (document as { visibilityState?: string }).visibilityState;
}

const redraws = () => vi.mocked(logDebug).mock.calls.filter((c) => c[1] === "terminal canvas redrawn");

/** A renderer after its first frame, with the patch, and its keeper. */
function kept(id = "t1"): { renderer: FakeRenderer; keeper: CanvasKeeper } {
  const renderer = new FakeRenderer("#000000");
  const keeper = keepCanvasScale({ renderer } as unknown as Pick<Terminal, "renderer">, id);
  expect(keeper).not.toBeNull();
  renderer.frame(SIZE);
  renderer.resized.length = 0;
  renderer.rendered.length = 0;
  renderer.drawnAt.length = 0;
  renderer.canvas.widthWrites.length = 0;
  return { renderer, keeper: keeper! };
}

/** The renderer made its canvas again and drew all of its rows in its last frame. */
function expectRedrawn(renderer: FakeRenderer) {
  expect(renderer.canvas.widthWrites).toEqual([0, 80 * 8 * 2]);
  expect(renderer.resized).toEqual([SIZE]);
  expect(renderer.rendered).toEqual([true]);
  expect(renderer.drawnAt).toEqual([{ a: 2, d: 2 }]);
  expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
}

function expectNotRedrawn(renderer: FakeRenderer) {
  expect(renderer.canvas.widthWrites).toEqual([]);
  expect(renderer.resized).toEqual([]);
  expect(renderer.rendered.every((forced) => !forced)).toBe(true);
}

describe("the canvas redraw after a window event", () => {
  beforeEach(() => {
    vi.mocked(logDebug).mockClear();
    vi.mocked(logInfo).mockClear();
    vi.mocked(logWarn).mockClear();
    resetTerminalCanvasForTest();
    setRatio(2);
  });
  afterEach(() => {
    restoreRatio();
    restoreVisibility();
  });

  it("TRM-FR-LXHQ: a focus of the window makes a discarded canvas again and draws all rows on the next frame", () => {
    const { renderer } = kept();
    renderer.ctx.discardSurface();
    window.dispatchEvent(new Event("focus"));
    expect(renderer.resized).toEqual([]);
    renderer.frame(SIZE);
    expectRedrawn(renderer);
    renderer.frame(SIZE);
    expect(renderer.resized).toEqual([SIZE]);
    expect(renderer.rendered).toEqual([true, false]);
  });

  it.each([
    ["focus", "focus", () => window.dispatchEvent(new Event("focus"))],
    ["pageshow", "visible", () => window.dispatchEvent(new Event("pageshow"))],
    [
      "visibilitychange to visible",
      "visible",
      () => {
        setVisibility("visible");
        document.dispatchEvent(new Event("visibilitychange"));
      },
    ],
  ])("TRM-FR-LXHQ, TRM-FR-LNOZ: %s redraws the canvas and gives one DEBUG with its reason", (_name, reason, fire) => {
    const { renderer } = kept();
    fire();
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason, terminals: 1 }]]);
    renderer.frame(SIZE);
    expectRedrawn(renderer);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a window that becomes hidden redraws nothing and gives no record", () => {
    const { renderer } = kept();
    setVisibility("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    renderer.frame(SIZE);
    expectNotRedrawn(renderer);
    expect(redraws()).toEqual([]);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: one event redraws every terminal once and gives one DEBUG with the count", () => {
    const all = [kept("t1"), kept("t2"), kept("t3")];
    window.dispatchEvent(new Event("focus"));
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "focus", terminals: 3 }]]);
    for (const { renderer } of all) {
      renderer.frame(SIZE);
      expectRedrawn(renderer);
      for (let i = 0; i < 5; i++) renderer.frame(SIZE);
      expect(renderer.resized).toEqual([SIZE]);
    }
    expect(redraws()).toHaveLength(1);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a shown tab redraws only its own terminal, with one DEBUG", () => {
    const one = kept("t1");
    const two = kept("t2");
    one.keeper.redraw("shown");
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "shown", terminals: 1 }]]);
    one.renderer.frame(SIZE);
    two.renderer.frame(SIZE);
    expectRedrawn(one.renderer);
    expectNotRedrawn(two.renderer);
  });

  it("TRM-FR-LXHQ: two events before one frame give one redraw", () => {
    const { renderer } = kept();
    window.dispatchEvent(new Event("focus"));
    window.dispatchEvent(new Event("pageshow"));
    renderer.frame(SIZE);
    renderer.frame(SIZE);
    expect(renderer.resized).toEqual([SIZE]);
    expect(renderer.rendered).toEqual([true, false]);
  });

  it("TRM-FR-KZPU, TRM-FR-LXHQ, TRM-FR-LNOZ: a redraw and a lost state in one frame give one resize at the scale", () => {
    const { renderer } = kept();
    window.dispatchEvent(new Event("focus"));
    renderer.ctx.resetTransform();
    renderer.frame(SIZE);
    expectRedrawn(renderer);
    expect(repairs().map((c) => (c[2] as { reason: string }).reason)).toEqual(["state_lost"]);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a redraw alone is not a repair", () => {
    const { renderer } = kept();
    window.dispatchEvent(new Event("focus"));
    renderer.frame(SIZE);
    expect(repairs()).toEqual([]);
  });

  it("TRM-FR-KZPU, TRM-FR-LXHQ: a redraw and a new pixel ratio in one frame draw at the new ratio", () => {
    const { renderer } = kept();
    window.dispatchEvent(new Event("focus"));
    setRatio(1);
    renderer.frame(SIZE);
    expect(renderer.devicePixelRatio).toBe(1);
    expect({ width: renderer.canvas.width, height: renderer.canvas.height }).toEqual({ width: 80 * 8, height: 24 * 16 });
    expect(renderer.resized).toEqual([SIZE]);
    expect(renderer.drawnAt).toEqual([{ a: 1, d: 1 }]);
    expect(repairs().map((c) => (c[2] as { reason: string }).reason)).toEqual(["pixel_ratio"]);
  });

  it("TRM-FR-LXHQ: a frame with no size keeps the redraw for the next frame", () => {
    const forced: (boolean | undefined)[] = [];
    let resized = 0;
    const renderer = {
      devicePixelRatio: 2,
      render: (_buffer: unknown, forceAll?: boolean) => forced.push(forceAll),
      resize: () => {
        resized += 1;
      },
    };
    keepCanvasScale({ renderer } as unknown as Pick<Terminal, "renderer">, "t1");
    window.dispatchEvent(new Event("focus"));
    renderer.render({});
    expect(resized).toBe(0);
    renderer.render({ getDimensions: () => SIZE });
    expect(resized).toBe(1);
    expect(forced).toEqual([undefined, true]);
  });

  it("TRM-FR-KZPU, TRM-FR-LXHQ: a renderer with no context and no canvas still resizes and draws all rows", () => {
    const calls: { forceAll: boolean | undefined; resized: number }[] = [];
    let resized = 0;
    const renderer = {
      devicePixelRatio: 2,
      render: (_buffer: unknown, forceAll?: boolean) => calls.push({ forceAll, resized }),
      resize: () => {
        resized += 1;
      },
    };
    const keeper = keepCanvasScale({ renderer } as unknown as Pick<Terminal, "renderer">, "t1");
    keeper!.redraw("shown");
    renderer.render({ getDimensions: () => SIZE });
    expect(calls).toEqual([{ forceAll: true, resized: 1 }]);
  });

  it("TRM-FR-LXHQ: the window events are followed from the first terminal to the last", () => {
    const add = vi.spyOn(window, "addEventListener");
    const remove = vi.spyOn(window, "removeEventListener");
    const addDoc = vi.spyOn(document, "addEventListener");
    const removeDoc = vi.spyOn(document, "removeEventListener");
    try {
      const one = kept("t1");
      const two = kept("t2");
      const names = (spy: typeof add) => spy.mock.calls.map((c) => c[0]).filter((n) => ["focus", "pageshow", "visibilitychange"].includes(n));
      expect(names(add)).toEqual(["focus", "pageshow"]);
      expect(names(addDoc as unknown as typeof add)).toEqual(["visibilitychange"]);
      one.keeper.dispose();
      window.dispatchEvent(new Event("focus"));
      expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "focus", terminals: 1 }]]);
      one.renderer.frame(SIZE);
      expectNotRedrawn(one.renderer);
      two.keeper.dispose();
      expect(names(remove)).toEqual(["focus", "pageshow"]);
      expect(names(removeDoc as unknown as typeof add)).toEqual(["visibilitychange"]);
      window.dispatchEvent(new Event("focus"));
      expect(redraws()).toHaveLength(1);
      const three = kept("t3");
      expect(names(add)).toEqual(["focus", "pageshow", "focus", "pageshow"]);
      window.dispatchEvent(new Event("focus"));
      three.renderer.frame(SIZE);
      expectRedrawn(three.renderer);
    } finally {
      add.mockRestore();
      remove.mockRestore();
      addDoc.mockRestore();
      removeDoc.mockRestore();
    }
  });

  it("TRM-FR-LXHQ: a disposed terminal ignores a second dispose and a redraw", () => {
    const one = kept("t1");
    const two = kept("t2");
    one.keeper.dispose();
    one.keeper.dispose();
    one.keeper.redraw("shown");
    expect(redraws()).toEqual([]);
    window.dispatchEvent(new Event("focus"));
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "focus", terminals: 1 }]]);
    one.renderer.frame(SIZE);
    two.renderer.frame(SIZE);
    expectNotRedrawn(one.renderer);
    expectRedrawn(two.renderer);
  });

  it("TRM-FR-LXHQ: the reset for tests removes the terminals and the window events", () => {
    const { renderer, keeper } = kept();
    resetTerminalCanvasForTest();
    window.dispatchEvent(new Event("focus"));
    expect(redraws()).toEqual([]);
    keeper.redraw("shown");
    keeper.dispose();
    renderer.frame(SIZE);
    expectNotRedrawn(renderer);
    const next = kept("t2");
    window.dispatchEvent(new Event("focus"));
    next.renderer.frame(SIZE);
    expectRedrawn(next.renderer);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a library with no render hook follows no window event", () => {
    const add = vi.spyOn(window, "addEventListener");
    try {
      expect(keepCanvasScale({ renderer: {} } as unknown as Pick<Terminal, "renderer">, "t1", false)).toBeNull();
      expect(add.mock.calls.map((c) => c[0]).filter((n) => n === "focus")).toEqual([]);
      window.dispatchEvent(new Event("focus"));
      expect(redraws()).toEqual([]);
    } finally {
      add.mockRestore();
    }
  });
});
