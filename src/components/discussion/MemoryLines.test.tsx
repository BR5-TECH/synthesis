/** The memory lines of a discussion (`MMU-memory-ui.md`). */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type Handler = (event: { payload: unknown }) => void;
const listeners = new Map<string, Handler[]>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: Handler) => {
    listeners.set(name, [...(listeners.get(name) ?? []), cb]);
    return () => {};
  }),
  emit: vi.fn(async () => {}),
}));

import { AGENT_MEMORY_CHANGED } from "../../api";
import { resetLogBufferForTest } from "../../logging";
import { otherCommand } from "../../test/invokeMocks";
import type { Comment, MemoryEvent } from "../../types";
import { placeEvents, useMemoryLines } from "./MemoryLines";

const event = (id: string, at: string, over: Partial<MemoryEvent> = {}): MemoryEvent => ({
  id,
  scope: "project",
  at: `2026-01-01T00:00:${at}Z`,
  change: "added",
  entryId: `e-${id}`,
  title: `Title ${id}`,
  cause: "agent",
  turnId: "t1",
  undoable: true,
  ...over,
});
const comments = ["01", "05", "09"].map(
  (at) => ({ id: at, createdAt: `2026-01-01T00:00:${at}Z` }) as Comment,
);

let events: MemoryEvent[] = [];
let undoRefusal: string | null = null;

beforeEach(() => {
  resetLogBufferForTest();
  listeners.clear();
  events = [];
  undoRefusal = null;
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === "list_agent_memory_events") return Promise.resolve(events);
    if (cmd === "undo_agent_memory_change")
      return undoRefusal ? Promise.reject(undoRefusal) : Promise.resolve(null);
    if (cmd === "open_settings_window") return Promise.resolve(null);
    return otherCommand(cmd);
  });
});
afterEach(cleanup);

function Lines() {
  const lines = useMemoryLines("d1", comments);
  return (
    <>
      {comments.map((_, index) => (
        <div key={index}>{lines.after(index)}</div>
      ))}
    </>
  );
}

describe("the memory lines", () => {
  it("MMU-FR-AXXS, MMU-FR-TYAA: a line follows the comment of its turn, a review stands last, and a confirmation has none", () => {
    const placed = placeEvents(comments, [
      event("turn", "03"),
      event("same-second", "05"),
      event("confirmed", "03", { change: "confirmed" }),
      event("review", "30", { cause: "review" }),
    ]);
    expect([...placed].map(([index, list]) => [index, list.map((e) => e.id)])).toEqual([
      [1, ["turn", "same-second"]],
      [2, ["review"]],
    ]);
  });

  it("MMU-FR-AXXS, MMU-FR-PSDP: each change has its words, and the title opens the entry", async () => {
    events = [
      event("a", "03"),
      event("b", "03", { change: "revised", scope: "author" }),
      event("c", "03", { change: "superseded" }),
      event("d", "03", { change: "retired" }),
      event("e", "03", { change: "erased", title: "", undoable: false }),
    ];
    render(<Lines />);
    const lines = await screen.findAllByTestId("memory-line");
    expect(lines.map((line) => line.textContent)).toEqual([
      "Remembered: Title aUndo",
      "Updated: Title bUndo",
      "Replaced: Title cUndo",
      "Forgot: Title dUndo",
      "Erased from memory",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Title b" }));
    expect(invokeMock).toHaveBeenCalledWith(
      "open_settings_window",
      expect.objectContaining({ section: "global/memory:e-b" }),
    );
  });

  it("MMU-FR-PTPH: Undo reverses the change, and a refusal shows on the line", async () => {
    events = [event("a", "03")];
    undoRefusal = "undo_not_possible";
    render(<Lines />);
    fireEvent.click(await screen.findByRole("button", { name: "Undo: Remembered Title a" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("changed later");
    undoRefusal = null;
    fireEvent.click(screen.getByRole("button", { name: "Undo: Remembered Title a" }));
    expect(await screen.findByText(/Undone/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Undo/ })).toBeNull();
  });

  it("MMU-FR-GPZU: a change of this discussion is read again, and one of another is not", async () => {
    render(<Lines />);
    await vi.waitFor(() => expect(listeners.get(AGENT_MEMORY_CHANGED)).toHaveLength(1));
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_agent_memory_events", { discussionId: "d1" }),
    );
    const reads = () =>
      invokeMock.mock.calls.filter(([cmd]) => cmd === "list_agent_memory_events").length;
    const before = reads();
    events = [event("a", "03")];
    const send = (discussionId: string) =>
      act(async () => {
        for (const cb of listeners.get(AGENT_MEMORY_CHANGED) ?? []) {
          cb({ payload: { scope: "project", discussionId } });
        }
      });
    await send("other");
    expect(reads()).toBe(before);
    await send("d1");
    expect(await screen.findByText("Title a")).toBeInTheDocument();
  });
});
