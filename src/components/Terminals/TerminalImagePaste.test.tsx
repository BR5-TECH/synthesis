// The image paste of an open terminal tab (`TRM-terminals.md` TRM-FR-AJNK,
// TRM-FR-DHEM; `TRS-terminal-sessions.md` TRS-FR-ZDUI, TRS-FR-QTAW).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, waitFor } from "@testing-library/react";
import { fakeTerminals, type FakeTerminal } from "../../test/ghosttyMock";
import { refreshTerminals } from "../../state/terminals";
import { releaseTerminalView, terminalViewStarted } from "../../state/terminalViews";
import { logInfo } from "../../logging";
import { resetToasts, visibleToasts } from "../../state/toasts";
import { TerminalTab } from "./TerminalTab";
import { commands, resetTerminalFixtures, serve, session } from "./terminalFixtures";
import type { TerminalSummary } from "../../types";

vi.mock("@tauri-apps/api/core", async () => {
  const f = await import("./terminalFixtures");
  return { invoke: f.invokeMock, Channel: f.FakeChannel };
});
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./terminalFixtures")).listenMock,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("../../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);

async function open(id: string, overrides: Partial<TerminalSummary> = {}) {
  serve("list_terminals", () => [session({ id, ...overrides })]);
  await act(() => refreshTerminals());
  render(<TerminalTab terminalId={id} />);
  await act(() => terminalViewStarted(id));
  const term = fakeTerminals.find((t) => (t.opened as HTMLElement | null)?.dataset.terminalId === id) as FakeTerminal;
  return term;
}

/** A paste event whose clipboard holds `text` and the files `files`. */
function pasteEvent(text: string, files: File[]): Event {
  const event = new Event("paste", { bubbles: true, cancelable: true });
  const items = [
    ...(text ? [{ kind: "string", type: "text/plain", getAsFile: () => null }] : []),
    ...files.map((file) => ({ kind: "file", type: file.type, getAsFile: () => file })),
  ];
  Object.defineProperty(event, "clipboardData", {
    value: { getData: (type: string) => (type === "text/plain" ? text : ""), items },
  });
  return event;
}

function paste(term: FakeTerminal, event: Event) {
  act(() => {
    (term.opened as HTMLElement).dispatchEvent(event);
  });
}

const image = (type = "image/png") => new File([PNG], "shot.png", { type });

describe("the image paste of an open terminal tab", () => {
  beforeEach(() => {
    resetTerminalFixtures();
    resetToasts();
    serve("attach_terminal", { state: "running", historyBytes: 0 });
    serve("acknowledge_terminal_output", null);
    serve("resize_terminal", null);
    serve("detach_terminal", null);
    serve("write_terminal_input", null);
    serve("save_terminal_paste_image", "/tmp/synthesis-paste/paste-1.png");
    vi.mocked(logInfo).mockClear();
  });
  afterEach(() => cleanup());

  it("TRM-FR-AJNK, TRS-FR-ZDUI: an image with no text is saved, and its path is pasted", async () => {
    const term = await open("a");
    const event = pasteEvent("", [image()]);
    paste(term, event);
    expect(event.defaultPrevented).toBe(true);
    await waitFor(() => expect(term.pasted).toEqual(["/tmp/synthesis-paste/paste-1.png"]));
    const [save] = commands("save_terminal_paste_image");
    expect(save.args).toEqual({ terminalId: "a", mime: "image/png", data: btoa(String.fromCharCode(...PNG)) });
    expect(visibleToasts()).toEqual([]);
  });

  it("TRM-FR-AJNK, TRS-FR-ZDUI: an image larger than one encoding chunk goes whole", async () => {
    const big = new Uint8Array(0x8000 * 2 + 3).map((_, at) => (at * 31) & 0xff);
    const term = await open("a");
    paste(term, pasteEvent("", [new File([big], "big.png", { type: "image/png" })]));
    await waitFor(() => expect(term.pasted).toHaveLength(1));
    const [save] = commands("save_terminal_paste_image");
    const sent = Uint8Array.from(atob(save.args.data as string), (c) => c.charCodeAt(0));
    expect(sent).toEqual(big);
  });

  it("TRM-FR-AJNK: a terminal that is gone when the save ends gets nothing, and the drop is logged", async () => {
    let finish: (path: string) => void = () => {};
    serve("save_terminal_paste_image", () => new Promise<string>((resolve) => (finish = resolve)));
    const term = await open("a");
    paste(term, pasteEvent("", [image()]));
    await waitFor(() => expect(commands("save_terminal_paste_image")).toHaveLength(1));
    act(() => releaseTerminalView("a"));
    await act(async () => finish("/tmp/synthesis-paste/late.png"));
    await waitFor(() =>
      expect(vi.mocked(logInfo)).toHaveBeenCalledWith(["frontend"], "terminal image paste dropped", {
        terminalId: "a",
        cause: "terminal_gone",
      }),
    );
    expect(term.pasted).toEqual([]);
  });

  it("TRM-FR-AJNK, TRM-FR-DHEM: text wins over an image on the same clipboard", async () => {
    const term = await open("a");
    paste(term, pasteEvent("echo hi", [image()]));
    expect(term.pasted).toEqual(["echo hi"]);
    await act(async () => {});
    expect(commands("save_terminal_paste_image")).toEqual([]);
  });

  it("TRM-FR-AJNK: a file that is not an image pastes nothing", async () => {
    const term = await open("a");
    paste(term, pasteEvent("", [new File(["x"], "a.txt", { type: "text/plain" })]));
    await act(async () => {});
    expect(term.pasted).toEqual([]);
    expect(commands("save_terminal_paste_image")).toEqual([]);
    expect(visibleToasts()).toEqual([]);
  });

  it("TRM-FR-AJNK, TRS-FR-QTAW: a session that is not on the host saves nothing and shows an Info toast", async () => {
    const term = await open("vm", { kind: "microsandbox_shell", runsIn: "microsandbox" });
    paste(term, pasteEvent("", [image()]));
    await waitFor(() =>
      expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([
        ["Info", "Image paste works only in a host terminal."],
      ]),
    );
    expect(commands("save_terminal_paste_image")).toEqual([]);
    expect(term.pasted).toEqual([]);
  });

  it("TRM-FR-AJNK, TRS-FR-QTAW: a failed save pastes nothing and shows an Error toast", async () => {
    serve("save_terminal_paste_image", () => {
      throw { code: "write_failed" };
    });
    const term = await open("a");
    paste(term, pasteEvent("", [image()]));
    await waitFor(() =>
      expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([["Error", "The image could not be pasted."]]),
    );
    expect(term.pasted).toEqual([]);
  });

  it("TRM-FR-AJNK, TRS-FR-QTAW: a backend refusal for a session off the host shows the Info toast", async () => {
    serve("save_terminal_paste_image", () => {
      throw { code: "image_paste_unsupported" };
    });
    const term = await open("a");
    paste(term, pasteEvent("", [image()]));
    await waitFor(() =>
      expect(visibleToasts().map((t) => [t.level, t.title])).toEqual([
        ["Info", "Image paste works only in a host terminal."],
      ]),
    );
    expect(term.pasted).toEqual([]);
  });
});
