/**
 * The splitter of the HLD outline (`HLE-hld-editor.md` HLE-FR-KQDM,
 * HLE-FR-VWTB, HLE-FR-CNSY, HLE-FR-ZXNE, HLE-FR-PHJC, HLE-FR-DUSA).
 *
 * jsdom has no layout, so the width of the layout comes from a mock of
 * `getBoundingClientRect`, and a stub of `ResizeObserver` runs the observer
 * by hand.
 */
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../../logging";
import { loadAppPreferences, resetAppPreferencesCache } from "../../../state/appPreferences";
import { factoryState, gaps, hldIndex, plan } from "../../../test/factoryFixtures";
import { HldDocumentLayout } from "./HldLayout";
import type { HldEditor } from "./useHldEditor";

const load = <T,>(data: T | null) => ({ data, error: null, refresh: vi.fn() });

const NO_HEADINGS: never[] = [];

function hldEditor(over: Partial<HldEditor> = {}): HldEditor {
  const index = hldIndex();
  return {
    path: "docs/HLD.md",
    file: index.files[0],
    index,
    gaps: load(gaps()),
    state: load(factoryState()),
    plan: load(plan()),
    trace: load(null),
    headings: { subscribe: () => () => {}, getSnapshot: () => NO_HEADINGS, reveal: vi.fn() },
    ranges: () => [],
    selected: null,
    select: vi.fn(),
    activate: vi.fn(),
    view: "outline",
    setView: vi.fn(),
    outlineHidden: false,
    toggleOutline: vi.fn(),
    planner: "planner",
    architect: "architect",
    decompose: vi.fn(),
    planPart: vi.fn(),
    selectionPlan: vi.fn(() => null),
    analyzeGaps: vi.fn(),
    chipNote: () => null,
    ...over,
  };
}

/** The width of the layout that the mock gives. */
let layoutWidth: number;
/** The observers that the component made. */
let observers: (() => void)[];
/** The stored value of `hld_outline_width_px`, and what each save carried. */
let stored: number | undefined;
let saves: unknown[];
let saveFails: boolean;
/** Holds the answer of `load_app_preferences` where a test needs it late. */
let loadGate: Promise<void> | null;

const originalObserver = globalThis.ResizeObserver;

beforeEach(() => {
  resetLogBufferForTest();
  resetAppPreferencesCache();
  layoutWidth = 1600;
  observers = [];
  stored = undefined;
  saves = [];
  saveFails = false;
  loadGate = null;
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    const width = this.classList.contains("hld-layout") ? layoutWidth : 0;
    return { left: 0, top: 0, width, height: 400, right: width, bottom: 400, x: 0, y: 0 } as DOMRect;
  });
  globalThis.ResizeObserver = class {
    private readonly callback: () => void;
    constructor(callback: () => void) {
      this.callback = callback;
      observers.push(callback);
    }
    observe() {}
    unobserve() {}
    disconnect() {
      observers = observers.filter((o) => o !== this.callback);
    }
  } as unknown as typeof ResizeObserver;
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "append_log_records":
        return undefined;
      case "load_app_preferences":
        if (loadGate) await loadGate;
        return stored === undefined ? {} : { hldOutlineWidthPx: stored };
      case "save_app_preferences":
        if (saveFails) throw new Error("disk full");
        saves.push((args.preferences as { hldOutlineWidthPx?: number }).hldOutlineWidthPx);
        return undefined;
      default:
        throw new Error(`unexpected ${cmd}`);
    }
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  globalThis.ResizeObserver = originalObserver;
  resetLogBufferForTest();
});

const splitter = () => screen.getByRole("separator", { name: "Outline width" });
const layoutEl = () => document.querySelector<HTMLElement>(".hld-layout")!;
const cssWidth = () => layoutEl().style.getPropertyValue("--hld-outline-width");
const now = () => splitter().getAttribute("aria-valuenow");

const renderLayout = async () => {
  render(<HldDocumentLayout hld={hldEditor()}>doc</HldDocumentLayout>);
  await act(async () => {
    await loadAppPreferences();
  });
};
const resizeLayout = (width: number) => {
  layoutWidth = width;
  act(() => observers.forEach((o) => o()));
};
const drag = (from: number, to: number[], end: "up" | "cancel" = "up") => {
  fireEvent.pointerDown(splitter(), { clientX: from, button: 0, pointerId: 1 });
  to.forEach((x) => fireEvent.pointerMove(splitter(), { clientX: x, pointerId: 1 }));
  if (end === "up") fireEvent.pointerUp(splitter(), { clientX: to[to.length - 1], pointerId: 1 });
  else fireEvent.pointerCancel(splitter(), { pointerId: 1 });
};

describe("the splitter", () => {
  it("HLE-FR-KQDM, HLE-FR-PHJC: a focusable vertical separator named Outline width stands between the outline and the document", async () => {
    await renderLayout();
    const el = splitter();
    expect(el).toHaveAttribute("aria-orientation", "vertical");
    expect(el).toHaveAttribute("tabindex", "0");
    expect(el).toHaveAttribute("aria-valuenow", "264");
    expect(el).toHaveAttribute("aria-valuemin", "180");
    expect(el).toHaveAttribute("aria-valuemax", "480");
    expect(screen.getByTestId("hld-outline").nextElementSibling).toBe(el);
    expect(el.nextElementSibling).toHaveClass("hld-layout__doc");
  });

  it("HLE-FR-ZXNE: an outline that was never resized is 264px wide", async () => {
    await renderLayout();
    expect(cssWidth()).toBe("264px");
  });

  it("HLE-FR-WLMF, HLE-FR-KQDM: a hidden outline has no splitter", () => {
    render(<HldDocumentLayout hld={hldEditor({ outlineHidden: true })}>doc</HldDocumentLayout>);
    expect(screen.queryByRole("separator")).toBeNull();
  });
});

describe("the drag", () => {
  it("HLE-FR-KQDM, HLE-FR-ZXNE: the width follows the pointer while it moves, and is saved once when the drag ends", async () => {
    await renderLayout();
    fireEvent.pointerDown(splitter(), { clientX: 264, button: 0, pointerId: 1 });
    fireEvent.pointerMove(splitter(), { clientX: 300, pointerId: 1 });
    expect(now()).toBe("300");
    expect(cssWidth()).toBe("300px");
    fireEvent.pointerMove(splitter(), { clientX: 340, pointerId: 1 });
    expect(cssWidth()).toBe("340px");
    expect(saves).toEqual([]);
    fireEvent.pointerUp(splitter(), { clientX: 340, pointerId: 1 });
    await waitFor(() => expect(saves).toEqual([340]));
    expect(now()).toBe("340");
  });

  it("HLE-FR-KQDM: a drag that the system cancels restores the width before the drag and saves nothing", async () => {
    await renderLayout();
    drag(264, [350, 400], "cancel");
    expect(now()).toBe("264");
    expect(cssWidth()).toBe("264px");
    await act(async () => {});
    expect(saves).toEqual([]);
    fireEvent.pointerMove(splitter(), { clientX: 500, pointerId: 1 });
    expect(now()).toBe("264");
  });

  it("HLE-FR-ZXNE: a drag that ends at its starting width saves nothing", async () => {
    await renderLayout();
    drag(264, [300, 264]);
    await act(async () => {});
    expect(saves).toEqual([]);
    expect(now()).toBe("264");
  });

  it("HLE-FR-VWTB: the width stays within 180 and 480", async () => {
    await renderLayout();
    drag(264, [5000]);
    expect(now()).toBe("480");
    await waitFor(() => expect(saves).toEqual([480]));
    drag(480, [-5000]);
    expect(now()).toBe("180");
    await waitFor(() => expect(saves).toEqual([480, 180]));
  });

  it("HLE-FR-VWTB: the document column keeps 480px of the layout", async () => {
    layoutWidth = 800;
    await renderLayout();
    expect(splitter()).toHaveAttribute("aria-valuemax", "320");
    drag(264, [900]);
    expect(now()).toBe("320");
    await waitFor(() => expect(saves).toEqual([320]));
  });
});

describe("the keys", () => {
  it("HLE-FR-PHJC, HLE-FR-ZXNE: the arrow keys change the width by 16px, Home and End set the bounds, each saved at once", async () => {
    await renderLayout();
    splitter().focus();
    fireEvent.keyDown(splitter(), { key: "ArrowRight" });
    expect(now()).toBe("280");
    fireEvent.keyDown(splitter(), { key: "ArrowLeft" });
    fireEvent.keyDown(splitter(), { key: "ArrowLeft" });
    expect(now()).toBe("248");
    fireEvent.keyDown(splitter(), { key: "End" });
    expect(now()).toBe("480");
    fireEvent.keyDown(splitter(), { key: "Home" });
    expect(now()).toBe("180");
    await waitFor(() => expect(saves).toEqual([280, 264, 248, 480, 180]));
  });

  it("HLE-FR-PHJC, HLE-FR-VWTB: a key at a bound changes nothing and saves nothing; other keys are ignored", async () => {
    stored = 180;
    await renderLayout();
    await waitFor(() => expect(now()).toBe("180"));
    fireEvent.keyDown(splitter(), { key: "ArrowLeft" });
    fireEvent.keyDown(splitter(), { key: "Home" });
    fireEvent.keyDown(splitter(), { key: "Enter" });
    await act(async () => {});
    expect(now()).toBe("180");
    expect(saves).toEqual([]);
  });

  it("HLE-FR-PHJC, HLE-FR-VWTB: End sets the widest outline that the layout allows", async () => {
    layoutWidth = 900;
    await renderLayout();
    fireEvent.keyDown(splitter(), { key: "End" });
    expect(now()).toBe("420");
    await waitFor(() => expect(saves).toEqual([420]));
  });
});

describe("the stored width", () => {
  it("HLE-FR-ZXNE: the next start shows the saved width", async () => {
    stored = 360;
    await renderLayout();
    expect(now()).toBe("360");
    expect(cssWidth()).toBe("360px");
  });

  it("HLE-FR-ZXNE: a width that the author set before the record loaded wins", async () => {
    stored = 400;
    let release = () => {};
    loadGate = new Promise<void>((resolve) => {
      release = resolve;
    });
    render(<HldDocumentLayout hld={hldEditor()}>doc</HldDocumentLayout>);
    fireEvent.keyDown(splitter(), { key: "ArrowRight" });
    expect(now()).toBe("280");
    await act(async () => {
      release();
      await loadAppPreferences();
    });
    expect(now()).toBe("280");
  });

  it("HLE-FR-ZXNE: a failed save leaves the new width on the screen", async () => {
    saveFails = true;
    await renderLayout();
    fireEvent.keyDown(splitter(), { key: "ArrowRight" });
    await act(async () => {});
    expect(now()).toBe("280");
  });
});

describe("the size of the layout", () => {
  it("HLE-FR-CNSY, HLE-FR-VWTB: the width is limited again when the layout changes size", async () => {
    stored = 400;
    await renderLayout();
    expect(now()).toBe("400");
    resizeLayout(800);
    expect(now()).toBe("320");
    expect(cssWidth()).toBe("320px");
    expect(splitter()).toHaveAttribute("aria-valuemax", "320");
    expect(saves).toEqual([]);
    resizeLayout(1600);
    expect(now()).toBe("400");
  });

  it("HLE-FR-CNSY, HLE-FR-DUSA: where the layout is narrower than 680px the splitter is hidden", async () => {
    await renderLayout();
    resizeLayout(679);
    expect(screen.queryByRole("separator")).toBeNull();
    expect(screen.getByTestId("hld-outline")).toBeInTheDocument();
    resizeLayout(680);
    expect(now()).toBe("200");
  });

  it("HLE-FR-CNSY: a layout of 680px or more shows the splitter at the first measure", async () => {
    layoutWidth = 500;
    await renderLayout();
    expect(screen.queryByRole("separator")).toBeNull();
  });

  it("HLE-FR-CNSY: an environment without ResizeObserver still shows the splitter", async () => {
    // @ts-expect-error the test removes the observer
    delete globalThis.ResizeObserver;
    await renderLayout();
    expect(now()).toBe("264");
  });
});

describe("HldOutlineSplitter: edge cases of a drag and of the keys", () => {
  it("HLE-FR-KQDM, HLE-FR-DUSA: a drag that runs when the splitter leaves does not keep its width", async () => {
    await renderLayout();
    fireEvent.pointerDown(splitter(), { clientX: 400, button: 0, pointerId: 1 });
    fireEvent.pointerMove(splitter(), { clientX: 460, pointerId: 1 });
    expect(layoutEl()).toHaveAttribute("data-dragging", "true");
    expect(cssWidth()).toBe("324px");
    // The layout stacks, so the splitter is gone before the pointer is up.
    resizeLayout(600);
    expect(screen.queryByRole("separator", { name: "Outline width" })).toBeNull();
    // The layout grows again: the stored width shows, and no drag is left.
    resizeLayout(1600);
    expect(layoutEl()).not.toHaveAttribute("data-dragging");
    expect(cssWidth()).toBe("264px");
    expect(saves).toEqual([]);
  });

  it("HLE-FR-PHJC: an arrow key with a modifier changes nothing and is left to the browser", async () => {
    await renderLayout();
    const press = (init: KeyboardEventInit) => fireEvent.keyDown(splitter(), { key: "ArrowRight", ...init });
    press({ ctrlKey: true });
    press({ altKey: true });
    press({ metaKey: true });
    expect(now()).toBe("264");
    expect(saves).toEqual([]);
  });
});
