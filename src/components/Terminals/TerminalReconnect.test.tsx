// A terminal in a window of a remote environment, after its connection came back
// (`RNU-remote-environments-ui.md` RNU-FR-CNTN, RNU-FR-TLST).
import { act, cleanup, render, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { setWindowProjectId } from "../../api/invoke";
import { useResyncEpoch } from "../../state/resync";
import { refreshTerminals } from "../../state/terminals";
import { REMOTE_HISTORY_BYTES, resetTerminalViewsForTest, terminalViewStarted } from "../../state/terminalViews";
import { fakeTerminals } from "../../test/ghosttyMock";
import { TerminalTab } from "./TerminalTab";
import { commands, FakeChannel, resetTerminalFixtures, serve, session } from "./terminalFixtures";

const bus = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/core", async () => {
  const f = await import("./terminalFixtures");
  return { invoke: f.invokeMock, Channel: f.FakeChannel };
});
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    bus.set(name, handler);
    return () => bus.delete(name);
  },
}));
vi.mock("../../logging", () => ({ logDebug: vi.fn(), logInfo: vi.fn(), logWarn: vi.fn(), logError: vi.fn() }));

const PROJECT = "remote://b01d/home/me/acme";
const bytes = (text: string) => new TextEncoder().encode(text);
const push = (text: string) => act(() => (FakeChannel.last as FakeChannel<unknown>).push(bytes(text)));
const attaches = () => commands("attach_terminal").map(({ args }) => ({ after: args.after, most: args.most }));

beforeEach(() => {
  resetTerminalFixtures();
  resetTerminalViewsForTest();
  bus.clear();
  setWindowProjectId(PROJECT);
  for (const cmd of ["acknowledge_terminal_output", "resize_terminal", "detach_terminal"]) serve(cmd, null);
  serve("list_terminals", [session({ id: "a" })]);
});
afterEach(() => {
  cleanup();
  resetTerminalViewsForTest();
  setWindowProjectId(null);
});

it.each([
  { held: true, name: "keeps its content and adds the output of the meantime" },
  { held: false, name: "is made again where the history lost that output" },
])("RNU-FR-CNTN, RNU-FR-TLST, TRS-FR-VQNB: a terminal $name", async ({ held }) => {
  await act(() => refreshTerminals());
  renderHook(() => useResyncEpoch());
  serve("attach_terminal", () => {
    // A frame of the history comes before the answer.
    (FakeChannel.last as FakeChannel<unknown>).push(bytes("old"));
    return { state: "running", historyBytes: 3, position: 1003, continued: false };
  });
  render(<TerminalTab terminalId="a" />);
  await act(() => terminalViewStarted("a"));
  push(" live");
  const [term] = fakeTerminals.slice(-1);
  expect(attaches()).toEqual([{ after: undefined, most: REMOTE_HISTORY_BYTES }]);

  serve("attach_terminal", (args) => {
    (FakeChannel.last as FakeChannel<unknown>).push(bytes(args.after ? "missed" : "whole"));
    return { state: "running", historyBytes: 6, position: 1014, continued: held && args.after !== undefined };
  });
  await act(async () => bus.get("project-continued")?.({ payload: { projectId: PROJECT } }));
  const again = { after: 1008, most: REMOTE_HISTORY_BYTES };
  if (held) {
    push(" more");
    expect(attaches().slice(1)).toEqual([again]);
    expect(term.disposed).toBe(false);
    const shown = term.written.map((data) => new TextDecoder().decode(data as Uint8Array));
    expect(shown.join("")).toBe("old livemissed more");
  } else {
    await waitFor(() => expect(attaches().slice(1)).toEqual([again, { after: undefined, most: REMOTE_HISTORY_BYTES }]));
    expect(term.disposed).toBe(true);
  }
});
