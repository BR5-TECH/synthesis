// The text size of an open terminal tab after a lost canvas state or a discarded drawing surface
// (`TRM-terminals.md` TRM-FR-KZPU, TRM-FR-LXHQ, TRM-FR-LNOZ).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, waitFor } from "@testing-library/react";
import { fakeNoRenderHook, fakeNoRenderer, fakeTerminals, type FakeTerminal } from "../../test/ghosttyMock";
import { refreshTerminals, upsertTerminal } from "../../state/terminals";
import { releaseTerminalView, terminalViewStarted } from "../../state/terminalViews";
import { TerminalTab } from "./TerminalTab";
import { commands, resetTerminalFixtures, serve, session } from "./terminalFixtures";
import { logDebug, logInfo, logWarn } from "../../logging";

vi.mock("@tauri-apps/api/core", async () => {
  const f = await import("./terminalFixtures");
  return { invoke: f.invokeMock, Channel: f.FakeChannel };
});
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./terminalFixtures")).listenMock,
}));
vi.mock("../../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

async function open(id: string, theme: string) {
  serve("list_terminals", () => [session({ id, theme: theme as never })]);
  await act(() => refreshTerminals());
  render(<TerminalTab terminalId={id} />);
  await act(() => terminalViewStarted(id));
}

function termsOf(id: string): FakeTerminal[] {
  return fakeTerminals.filter((t) => (t.opened as HTMLElement | null)?.dataset.terminalId === id);
}

const ORIGINAL_RATIO = Object.getOwnPropertyDescriptor(window, "devicePixelRatio");

function setRatio(ratio: number) {
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: ratio });
}

function restoreRatio() {
  if (ORIGINAL_RATIO) Object.defineProperty(window, "devicePixelRatio", ORIGINAL_RATIO);
  else delete (window as { devicePixelRatio?: number }).devicePixelRatio;
}

/** Opens the tabs of `ids` one after the other; only the last one stays shown. */
async function openTabs(ids: string[]) {
  serve("list_terminals", () => ids.map((id) => session({ id, theme: "paper" })));
  await act(() => refreshTerminals());
  for (const id of ids) {
    cleanup();
    render(<TerminalTab terminalId={id} />);
    await act(() => terminalViewStarted(id));
  }
}

const redraws = () => vi.mocked(logDebug).mock.calls.filter((c) => c[1] === "terminal canvas redrawn");

/** One frame of `term`; returns whether it made the canvas again and drew all rows. */
function redrawnOnFrame(term: FakeTerminal): boolean {
  const renderer = term.renderer!;
  const resizes = renderer.resized.length;
  renderer.canvas.widthWrites.length = 0;
  renderer.frame(term);
  return (
    renderer.resized.length === resizes + 1 &&
    renderer.canvas.widthWrites[0] === 0 &&
    renderer.rendered[renderer.rendered.length - 1] === true &&
    renderer.drawnAt[renderer.drawnAt.length - 1].a === 2
  );
}

const repairs = () => vi.mocked(logInfo).mock.calls.filter((c) => c[1] === "terminal canvas repaired");

describe("the canvas of an open terminal tab", () => {
  beforeEach(() => {
    resetTerminalFixtures();
    serve("attach_terminal", { state: "running", historyBytes: 0 });
    serve("acknowledge_terminal_output", null);
    serve("resize_terminal", null);
    serve("detach_terminal", null);
    serve("write_terminal_input", null);
    vi.mocked(logDebug).mockClear();
    vi.mocked(logInfo).mockClear();
    vi.mocked(logWarn).mockClear();
    // A Retina display: a lost state draws the text at half its size.
    setRatio(2);
  });
  afterEach(() => {
    cleanup();
    restoreRatio();
  });

  it("TRM-FR-KZPU, TRM-FR-LNOZ: a terminal whose canvas state is lost draws at its scale again on the next frame", async () => {
    await open("a", "paper");
    const [term] = termsOf("a");
    const renderer = term.renderer!;
    renderer.frame(term);
    renderer.ctx.resetTransform();
    renderer.frame(term);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(renderer.rendered[renderer.rendered.length - 1]).toBe(true);
    expect(repairs()).toEqual([[["frontend"], "terminal canvas repaired", { terminalId: "a", reason: "state_lost", ratio: 2 }]]);
  });

  it("TRM-FR-KZPU: a terminal made again for a theme change keeps its scale too", async () => {
    await open("a", "paper");
    act(() => upsertTerminal(session({ id: "a", theme: "sand" })));
    await waitFor(() => expect(commands("attach_terminal")).toHaveLength(2));
    await act(() => terminalViewStarted("a"));
    const terms = termsOf("a");
    expect(terms).toHaveLength(2);
    const renderer = terms[1].renderer!;
    renderer.frame(terms[1]);
    renderer.ctx.resetTransform();
    renderer.frame(terms[1]);
    expect(renderer.ctx.getTransform()).toEqual({ a: 2, d: 2 });
    expect(renderer.resized[renderer.resized.length - 1]).toEqual({ cols: terms[1].cols, rows: terms[1].rows });
    expect(repairs()).toHaveLength(1);
  });

  it("TRM-FR-LNOZ: a terminal library without the render hook gives one WARN for the terminal, also over remakes", async () => {
    fakeNoRenderHook.on = true;
    await open("a", "paper");
    act(() => upsertTerminal(session({ id: "a", theme: "sand" })));
    await waitFor(() => expect(commands("attach_terminal")).toHaveLength(2));
    await act(() => terminalViewStarted("a"));
    const warns = vi.mocked(logWarn).mock.calls.filter((c) => c[1] === "terminal canvas scale not kept");
    expect(warns).toEqual([[["frontend"], "terminal canvas scale not kept", { terminalId: "a", reason: "no_renderer_hook" }]]);
    expect(vi.mocked(logWarn).mock.calls.filter((c) => c[1] === "terminal contrast not applied")).toEqual([]);
  });

  it("TRM-FR-LNOZ: a terminal library with no renderer gives one WARN for each requirement and each terminal", async () => {
    fakeNoRenderer.on = true;
    await open("a", "paper");
    cleanup();
    await open("b", "paper");
    const warns = vi.mocked(logWarn).mock.calls.map((c) => [c[1], (c[2] as { terminalId: string }).terminalId]);
    expect(warns.sort()).toEqual([
      ["terminal canvas scale not kept", "a"],
      ["terminal canvas scale not kept", "b"],
      ["terminal contrast not applied", "a"],
      ["terminal contrast not applied", "b"],
    ]);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a tab that shows again makes its canvas again and draws all rows on the next frame", async () => {
    await open("a", "paper");
    const [term] = termsOf("a");
    term.renderer!.frame(term);
    expect(redraws()).toEqual([]);
    cleanup();
    term.renderer!.ctx.discardSurface();
    render(<TerminalTab terminalId="a" />);
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "shown", terminals: 1 }]]);
    expect(redrawnOnFrame(term)).toBe(true);
    expect(redrawnOnFrame(term)).toBe(false);
    expect(termsOf("a")).toHaveLength(1);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a focus of the window redraws every open terminal, also the one of a hidden tab", async () => {
    await openTabs(["a", "b"]);
    const [a] = termsOf("a");
    const [b] = termsOf("b");
    a.renderer!.frame(a);
    b.renderer!.frame(b);
    expect(a.opened && (a.opened as HTMLElement).isConnected).toBe(false);
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "focus", terminals: 2 }]]);
    expect(redrawnOnFrame(a)).toBe(true);
    expect(redrawnOnFrame(b)).toBe(true);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a terminal made again for a theme change leaves no redraw of the old one", async () => {
    await open("a", "paper");
    act(() => upsertTerminal(session({ id: "a", theme: "sand" })));
    await waitFor(() => expect(commands("attach_terminal")).toHaveLength(2));
    await act(() => terminalViewStarted("a"));
    const [old, current] = termsOf("a");
    old.renderer!.frame(old);
    current.renderer!.frame(current);
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "focus", terminals: 1 }]]);
    expect(redrawnOnFrame(old)).toBe(false);
    expect(redrawnOnFrame(current)).toBe(true);
  });

  it("TRM-FR-LXHQ: a closed tab is redrawn no more, and the last close stops the window events", async () => {
    await openTabs(["a", "b"]);
    const [a] = termsOf("a");
    a.renderer!.frame(a);
    act(() => releaseTerminalView("a"));
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(redraws()).toEqual([[["frontend"], "terminal canvas redrawn", { reason: "focus", terminals: 1 }]]);
    expect(redrawnOnFrame(a)).toBe(false);
    cleanup();
    act(() => releaseTerminalView("b"));
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(redraws()).toHaveLength(1);
  });

  it("TRM-FR-LXHQ, TRM-FR-LNOZ: a library without the render hook redraws nothing when a tab shows or the window takes the focus", async () => {
    fakeNoRenderHook.on = true;
    await open("a", "paper");
    cleanup();
    render(<TerminalTab terminalId="a" />);
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(redraws()).toEqual([]);
  });

  it("TRM-FR-LXHQ: the focus of an element in the page redraws nothing", async () => {
    await open("a", "paper");
    const input = document.createElement("input");
    document.body.appendChild(input);
    try {
      act(() => input.focus());
      act(() => input.blur());
      expect(redraws()).toEqual([]);
    } finally {
      input.remove();
    }
  });
});
