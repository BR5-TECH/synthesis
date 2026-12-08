/**
 * A run of the rich target that waits for the author
 * (`../../specifications/ui/DFV-diff-viewer.md` DFV-FR-LPZY).
 *
 * Past `LIVE_RUN_LIMIT` runs a run becomes live only when the author reaches
 * for it. Until then it shows a drawing of the live surface, so the swap puts
 * a caret there and changes nothing else on screen. The run is rendered here
 * on its own: a whole Diff tab past the limit is slow in jsdom, and the tab's
 * own tests cover that it hands its runs the limit (DiffView.editing.test.tsx).
 */
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, waitFor } from "@testing-library/react";

vi.mock("mermaid", async () => (await import("../test/mermaidMock")).mermaidModule);

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

const { warnSpy, failKind } = vi.hoisted(() => ({
  warnSpy: vi.fn(),
  failKind: { left: 0 },
}));
vi.mock("../logging", async (original) => {
  const actual = await original<typeof import("../logging")>();
  return {
    ...actual,
    logWarn: (...args: Parameters<typeof actual.logWarn>) => {
      warnSpy(...args);
      return actual.logWarn(...args);
    },
  };
});
// A switch that makes the next read fail once: the drawing reads first, and
// the live surface that replaces it must read without a failure.
vi.mock("./diagramKind", async (original) => {
  const actual = await original<typeof import("./diagramKind")>();
  return {
    ...actual,
    diagramKindOfLanguage: (...args: Parameters<typeof actual.diagramKindOfLanguage>) => {
      if (failKind.left > 0) {
        failKind.left -= 1;
        throw new Error("the drawing failed");
      }
      return actual.diagramKindOfLanguage(...args);
    },
    diagramKindOf: (...args: Parameters<typeof actual.diagramKindOf>) => {
      if (failKind.left > 0) {
        failKind.left -= 1;
        throw new Error("the drawing failed");
      }
      return actual.diagramKindOf(...args);
    },
  };
});

import {
  EditableRichRun,
  posAt,
  resetRunPrintersForTest,
  type RichUnitMark,
} from "./DiffRichTarget";
import type { TargetEditing } from "./DiffTarget";
import { resetLogBufferForTest } from "../logging";
import { resetMermaidMock } from "../test/mermaidMock";
import { resetMermaidForTest } from "./markdownMermaidRender";

/** A heading, a list item, and a paragraph whose second word was replaced. */
const SOURCE = "# Title after\n\n- item after\n\npara after";
const UNITS: RichUnitMark[] = [
  { mark: "added", kind: "heading" },
  { mark: "added", kind: "list-item" },
  { mark: "added", kind: "paragraph", ranges: [[5, 10]] },
];

function editing(over: Partial<TargetEditing> = {}): TargetEditing {
  return {
    label: "notes.md, target revision",
    currentText: () => SOURCE,
    replaceLines: vi.fn(),
    ...over,
  };
}

interface RunProps {
  source?: string;
  units?: RichUnitMark[];
  editing?: TargetEditing;
  deferred?: boolean;
}

function run(props: RunProps = {}) {
  const source = props.source ?? SOURCE;
  return (
    <EditableRichRun
      source={source}
      from={0}
      to={source.split("\n").length}
      units={props.units ?? UNITS}
      editing={props.editing ?? editing()}
      deferred={props.deferred ?? true}
    />
  );
}

function renderRun(props: RunProps = {}) {
  const { container } = render(run(props));
  return container.querySelector<HTMLElement>(".diff-run")!;
}

/** The live surface of `el`, once the run has become live. */
async function liveSurface(el: HTMLElement): Promise<HTMLElement> {
  return waitFor(() => {
    const surface = el.querySelector<HTMLElement>(".ProseMirror[contenteditable]");
    expect(surface).not.toBeNull();
    return surface!;
  });
}

/** The live surface of `el`, once it holds the caret. */
async function focusedSurface(el: HTMLElement): Promise<HTMLElement> {
  const live = await liveSurface(el);
  await waitFor(() => expect(live.contains(document.activeElement)).toBe(true));
  return live;
}

/**
 * The classes of a surface that a style rule can read. `tiptap` is styled by
 * no rule, and `ProseMirror-focused` says only that the surface holds the focus.
 */
const classesOf = (el: HTMLElement) =>
  Array.from(el.classList)
    .filter((name) => name !== "ProseMirror-focused" && name !== "tiptap")
    .sort();

/**
 * `html` without the mark of a selected block. The caret can select a block
 * that has no text, which is how the caret shows there; a drawing has none.
 */
const unselected = (html: string) =>
  html
    .replace(/ ?ProseMirror-selectednode/g, "")
    .replace(/ draggable="true"/g, "")
    .replace(/ class=""/g, "");

/** The chain of wrappers from the run down to its document. */
function chainOf(el: HTMLElement): string[] {
  const chain: string[] = [];
  let at: HTMLElement | null = el.querySelector<HTMLElement>(".diff-run__doc");
  while (at && at !== el) {
    chain.unshift(`${at.tagName}.${classesOf(at).join(".")}`);
    at = at.parentElement;
  }
  return chain;
}

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "append_log_records"
      ? Promise.resolve()
      : Promise.reject(new Error(`unexpected command ${cmd}`)),
  );
  warnSpy.mockReset();
  failKind.left = 0;
  resetLogBufferForTest();
  resetMermaidForTest();
  resetMermaidMock();
  resetRunPrintersForTest();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a waiting run (DFV-FR-LPZY)", () => {
  it("DFV-FR-LPZY, DFV-FR-19: is drawn with the live surface's markup and marking, and takes no caret", () => {
    const el = renderRun();
    expect(el).not.toHaveAttribute("data-editing");
    const drawn = el.querySelector<HTMLElement>(".diff-run__doc");
    expect(drawn).not.toBeNull();
    // A drawing, not a surface.
    expect(el.querySelector("[contenteditable]")).toBeNull();
    expect(el.contains(document.activeElement)).toBe(false);
    // The marking sits on each block itself, as on the live surface.
    expect(el.querySelector(".diff-block")).toBeNull();
    const heading = drawn!.querySelector("h1");
    expect(heading).toHaveAttribute("data-mark", "added");
    expect(heading).toHaveAttribute("data-glyph", "+");
    expect(heading).toHaveAttribute("data-change", "add");
    expect(drawn!.querySelector("li")).toHaveAttribute("data-mark", "added");
    // DFV-FR-19: the words that differ inside the replaced paragraph.
    const para = drawn!.querySelector("p[data-kind='paragraph']");
    expect(para).toHaveAttribute("data-mark", "added");
    expect(para!.querySelector("mark.diff-word")).toHaveTextContent("after");
    // DFV-FR-50: the run still says what it will be.
    expect(el).toHaveAttribute("role", "textbox");
    expect(el).toHaveAttribute("tabindex", "0");
    expect(el).toHaveAttribute("aria-label", "notes.md, target revision");
  });

  it("DFV-FR-LPZY: a click puts the caret there and changes nothing else", async () => {
    const el = renderRun();
    const drawn = el.querySelector<HTMLElement>(".diff-run__doc")!;
    const markup = drawn.innerHTML;
    const classes = classesOf(drawn);
    const chain = chainOf(el);
    const changes = el.querySelectorAll("[data-change]").length;

    await act(async () => {
      fireEvent.mouseDown(el);
    });
    // Compared once the caret is there, so a change the focus makes shows.
    const live = await focusedSurface(el);
    expect(el).toHaveAttribute("data-editing", "true");
    expect(live.innerHTML).toBe(markup);
    expect(classesOf(live)).toEqual(classes);
    expect(chainOf(el)).toEqual(chain);
    // DFV-FR-EQOM: the change ruler finds the same changes.
    expect(el.querySelectorAll("[data-change]")).toHaveLength(changes);
  });

  it("DFV-FR-LPZY, DFV-FR-50: the focus that reaches the run by keyboard puts the caret there and changes nothing else", async () => {
    const el = renderRun();
    const markup = el.querySelector<HTMLElement>(".diff-run__doc")!.innerHTML;

    await act(async () => {
      fireEvent.focus(el);
    });
    const live = await focusedSurface(el);
    expect(live.innerHTML).toBe(markup);
  });

  it.each([
    ["code", "```ts\nconst a = 1;\n```", [{ mark: "added", kind: "code" }]],
    ["quote", "> a quote", [{ mark: "added", kind: "quote" }]],
    ["rule", "---", [{ mark: "added", kind: "rule" }]],
    [
      "table",
      "| a | b |\n| - | - |\n| 1 | 2 |",
      [
        { mark: "none", kind: "table-row" },
        { mark: "added", kind: "table-row" },
      ],
    ],
    [
      "task list",
      "- [x] done\n- [ ] open",
      [
        { mark: "added", kind: "list-item" },
        { mark: "none", kind: "list-item" },
      ],
    ],
    ["link", "see [the docs](https://example.com) now", [{ mark: "added", kind: "paragraph" }]],
    [
      "nested list",
      "- outer\n  - inner",
      [
        { mark: "none", kind: "list-item" },
        { mark: "added", kind: "list-item" },
      ],
    ],
    [
      "break and chip",
      "<!-- %% -->\n<!-- note -->\n\nNew words.",
      [
        { mark: "added", kind: "break" },
        { mark: "added", kind: "comment" },
        { mark: "added", kind: "paragraph" },
      ],
    ],
  ] as [string, string, RichUnitMark[]][])(
    "DFV-FR-LPZY: a waiting %s is drawn as the live surface draws it",
    async (_name, source, units) => {
      // Editable: the drawing against the same run once it is live.
      const el = renderRun({ source, units });
      const drawn = el.querySelector<HTMLElement>(".diff-run__doc")!;
      expect(drawn.querySelector(".ProseMirror-selectednode")).toBeNull();
      const markup = drawn.innerHTML;
      const checks = Array.from(drawn.querySelectorAll("input"), (input) => input.checked);
      await act(async () => {
        fireEvent.mouseDown(el);
      });
      const live = await focusedSurface(el);
      expect(unselected(live.innerHTML)).toBe(markup);
      expect(Array.from(live.querySelectorAll("input"), (input) => input.checked)).toEqual(checks);
      cleanup();

      // Inert: the drawing against a run that is live from the start.
      const inert = editing({ disabled: true });
      const waiting = renderRun({ source, units, editing: inert });
      const drawnInert = waiting.querySelector<HTMLElement>(".diff-run__doc")!.innerHTML;
      cleanup();
      const liveRun = renderRun({ source, units, editing: inert, deferred: false });
      expect(unselected((await liveSurface(liveRun)).innerHTML)).toBe(drawnInert);
    },
  );

  it("DFV-FR-LPZY: two waiting runs each keep their own drawing, also when mounted twice", () => {
    const other = "para other";
    const { container } = render(
      <StrictMode>
        {run()}
        {run({ source: other, units: [{ mark: "removed", kind: "paragraph" }] })}
      </StrictMode>,
    );
    const [first, second] = Array.from(container.querySelectorAll<HTMLElement>(".diff-run__doc"));
    // Each drawing holds its own document once, with its own marking.
    expect(first.children).toHaveLength(3);
    expect(first.textContent).toBe("Title afteritem afterpara after");
    expect(first.querySelectorAll("[data-mark='added']")).toHaveLength(3);
    expect(second.children).toHaveLength(1);
    expect(second.textContent).toBe(other);
    expect(second.querySelector("p")).toHaveAttribute("data-mark", "removed");
  });

  it("DFV-FR-LPZY: a waiting run draws again when its text, its marking, or its state changes", async () => {
    const edit = editing({ disabled: true });
    const { container, rerender } = render(run({ editing: edit }));
    const el = container.querySelector<HTMLElement>(".diff-run")!;
    expect(el.querySelector(".diff-run__doc")).toHaveAttribute("contenteditable", "false");

    // New text and a new marking, and the conflict resolved.
    const source = "# Title changed\n\n- item after\n\npara after";
    const quiet: RichUnitMark[] = UNITS.map((unit) => ({ ...unit, mark: "none", ranges: undefined }));
    rerender(run({ source, units: quiet, editing: editing() }));
    const drawn = el.querySelector<HTMLElement>(".diff-run__doc")!;
    expect(drawn).not.toHaveAttribute("contenteditable");
    expect(drawn.querySelector("h1")).toHaveTextContent("Title changed");
    expect(drawn.querySelector("[data-mark='added']")).toBeNull();
    expect(drawn.querySelector("mark.diff-word")).toBeNull();
    expect(el).toHaveAttribute("tabindex", "0");
    const markup = drawn.innerHTML;

    await act(async () => {
      fireEvent.mouseDown(el);
    });
    expect((await focusedSurface(el)).innerHTML).toBe(markup);
  });

  it("DFV-FR-LPZY, DFV-FR-53: an inert run is drawn the same way and reports itself read-only", () => {
    const el = renderRun({ editing: editing({ disabled: true }) });
    expect(el).toHaveAttribute("aria-readonly", "true");
    expect(el).not.toHaveAttribute("tabindex");
    const drawn = el.querySelector(".diff-run__doc");
    expect(drawn).toHaveAttribute("contenteditable", "false");
    expect(drawn!.querySelector("h1")).toHaveAttribute("data-mark", "added");
    expect(el.querySelector("[contenteditable='true']")).toBeNull();
  });
});

describe("a run that is live from the start (DFV-FR-LPZY)", () => {
  /** Run every frame that is due, as the browser would before the next paint. */
  async function nextFrames() {
    await act(async () => {
      vi.advanceTimersByTime(50);
    });
  }

  it("DFV-FR-LPZY: a run reached by the pointer takes the caret (control for the tests below)", async () => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    const el = renderRun();
    await act(async () => {
      fireEvent.mouseDown(el);
    });
    await nextFrames();
    expect(el.querySelector(".ProseMirror[contenteditable]")!.contains(document.activeElement)).toBe(true);
  });

  it("DFV-FR-LPZY, DFV-FR-EGFA: a run that holds a diagram is live from the start and takes no caret", async () => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    // A diagram draws itself after a delay, which a drawing cannot follow.
    const source = "```mermaid\ngraph TD\nA-->B\n```";
    const el = renderRun({ source, units: [{ mark: "added", kind: "code" }] });
    expect(el).toHaveAttribute("data-editing", "true");
    await nextFrames();
    // Nobody reached for it, so the caret stays where it was.
    expect(el.querySelector(".ProseMirror[contenteditable]")).not.toBeNull();
    expect(el.contains(document.activeElement)).toBe(false);
    expect(warnSpy).not.toHaveBeenCalled();
  });

  it("DFV-FR-LPZY: a run whose drawing fails is live from the start, takes no caret, and says why in the log", async () => {
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    failKind.left = 1;
    const el = renderRun();
    expect(failKind.left).toBe(0);
    expect(el).toHaveAttribute("data-editing", "true");
    await nextFrames();
    expect(el.contains(document.activeElement)).toBe(false);
    expect(warnSpy).toHaveBeenCalledWith(
      ["frontend"],
      "diff rich target: a waiting run could not be drawn",
      { error: "Error", sourceLength: SOURCE.length, units: UNITS.length },
    );
  });
});

describe("the caret position of a click (DFV-FR-LPZY)", () => {
  const BOX = { left: 100, right: 300, top: 50, bottom: 150, width: 200, height: 100 };

  function view(box: Partial<DOMRect>, answer: () => { pos: number } | null = () => ({ pos: 7 })) {
    return {
      dom: { getBoundingClientRect: () => box as DOMRect } as Element,
      posAtCoords: vi.fn(answer),
    };
  }

  it.each([
    ["inside", { left: 150, top: 80 }, { left: 150, top: 80 }],
    ["in the left padding", { left: 90, top: 80 }, { left: 101, top: 80 }],
    ["in the right padding", { left: 305, top: 80 }, { left: 299, top: 80 }],
    ["in the top padding", { left: 150, top: 48 }, { left: 150, top: 51 }],
    ["in the bottom padding", { left: 150, top: 152 }, { left: 150, top: 149 }],
    ["at a corner", { left: 400, top: 10 }, { left: 299, top: 51 }],
  ])("DFV-FR-LPZY: a point %s is read inside the document", (_name, at, expected) => {
    const v = view(BOX);
    expect(posAt(v, at)).toBe(7);
    expect(v.posAtCoords).toHaveBeenCalledWith(expected);
  });

  it("DFV-FR-LPZY: a document with no layout yet reads the point as it is", () => {
    const v = view({ left: 0, right: 2, top: 0, bottom: 2, width: 2, height: 2 });
    posAt(v, { left: 40, top: 40 });
    expect(v.posAtCoords).toHaveBeenCalledWith({ left: 40, top: 40 });
  });

  it("DFV-FR-LPZY: no position under the point, or a failed read, gives none", () => {
    expect(posAt(view(BOX, () => null), { left: 150, top: 80 })).toBeNull();
    const failing = view(BOX, () => {
      throw new Error("no layout");
    });
    expect(posAt(failing, { left: 150, top: 80 })).toBeNull();
  });
});
