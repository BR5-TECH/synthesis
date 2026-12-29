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
import { MEMORY_OWNER, otherCommand } from "../../test/invokeMocks";
import type { Comment, Discussion, MemoryEvent, ProjectAgent } from "../../types";
import { DiscussionSurface } from "./DiscussionSurface";
import { placeEvents, useMemoryLines } from "./MemoryLines";

const event = (id: string, at: string, over: Partial<MemoryEvent> = {}): MemoryEvent => ({
  id,
  owner: MEMORY_OWNER,
  scope: "project",
  at: `2026-01-01T00:00:${at}Z`,
  change: "added",
  entryId: `e-${id}`,
  title: `Title ${id}`,
  actor: null,
  importId: null,
  cause: "agent",
  turnId: "t1",
  dreamId: null,
  reason: null,
  kind: "fact",
  merged: false,
  undoable: true,
  undone: false,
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
    if (cmd === "undo_agent_memory_change") {
      if (undoRefusal) return Promise.reject(undoRefusal);
      // The entry is gone, and its text with it.
      events = events.map((e) => ({ ...e, title: "", undoable: false, undone: true }));
      return Promise.resolve(null);
    }
    if (cmd === "open_settings_window") return Promise.resolve(null);
    return otherCommand(cmd);
  });
});
afterEach(cleanup);

function Lines() {
  const lines = useMemoryLines("d1", comments, false);
  return (
    <>
      {comments.map((_, index) => (
        <div key={index}>{lines.after(index)}</div>
      ))}
    </>
  );
}

describe("the memory lines", () => {
  it("MMU-FR-AXXS: an event before the first loaded comment has no line until the earlier comments are read", () => {
    const old = event("old", "00", { at: "2025-12-31T20:00:00Z" });
    const placed = (earlier: boolean) =>
      [...placeEvents(comments, [old, event("turn", "00")], earlier).values()].flat().map((e) => e.id);
    expect(placed(true)).toEqual(["turn"]);
    expect(placed(false)).toEqual(["old", "turn"]);
  });

  it("MMU-FR-AXXS, MMU-FR-TYAA: a line follows the comment of its turn, a turn with no comment stands last, and a confirmation has none", () => {
    const placed = placeEvents(comments, [
      event("turn", "03"),
      event("same-second", "05"),
      event("confirmed", "03", { change: "confirmed" }),
      event("no-comment", "30"),
    ]);
    expect([...placed].map(([index, list]) => [index, list.map((e) => e.id)])).toEqual([
      [1, ["turn", "same-second"]],
      [2, ["no-comment"]],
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
    expect(await screen.findByText("Undone")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("undo_agent_memory_change", { owner: MEMORY_OWNER, eventId: "a" });
    expect(screen.getAllByTestId("memory-line")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /^Undo/ })).toBeNull();
  });

  it("MMU-FR-AXXS, CTA-FR-FKLG: a discussion shows the line below its comment, and the way to a Gerald with no model", async () => {
    events = [event("a", "03")];
    const said = (id: string, second: string): Comment => ({
      id,
      author: { kind: "human", login: "me" },
      body: `body ${id}`,
      quotes: [],
      attachments: [],
      createdAt: `2026-01-01T00:00:${second}Z`,
    });
    const discussion: Discussion = {
      id: "d1",
      target: { kind: "artifact", artifactId: "a.md" },
      fragmentTarget: null,
      comments: [said("one", "01"), said("two", "05"), said("three", "09")],
      resolved: false,
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: "2026-01-01T00:00:00Z",
    };
    const gerald = {
      scope: "builtin",
      availability: "model_unavailable",
      agent: { id: "gerald", nickname: "Gerald", title: "", modelId: "", instructions: "" },
    } as unknown as ProjectAgent;
    render(
      <DiscussionSurface
        discussion={discussion}
        owner="rail"
        agents={[gerald]}
        liveTurns={false}
        turnFailure="agent_unavailable"
        onReply={vi.fn(async () => undefined)}
        onSetResolved={vi.fn(async () => undefined)}
      />,
    );
    const line = await screen.findByTestId("memory-line");
    const follows = (a: Node, b: Node) =>
      (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    expect(follows(screen.getByText("body two"), line)).toBe(true);
    expect(follows(line, screen.getByText("body three"))).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Open Gerald settings" }));
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("open_settings_window", { section: "global/gerald" }),
    );
  });

  it("MMU-FR-GPZU, MMU-FR-HUZG: a change of this discussion is read again, and one of another discussion or of another memory is not", async () => {
    render(<Lines />);
    await vi.waitFor(() => expect(listeners.get(AGENT_MEMORY_CHANGED)).toHaveLength(1));
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_agent_memory_events", { owner: MEMORY_OWNER, discussionId: "d1" }),
    );
    const reads = () =>
      invokeMock.mock.calls.filter(([cmd]) => cmd === "list_agent_memory_events").length;
    const before = reads();
    events = [event("a", "03")];
    const send = (discussionId: string, owner = MEMORY_OWNER) =>
      act(async () => {
        for (const cb of listeners.get(AGENT_MEMORY_CHANGED) ?? []) {
          cb({ payload: { owner, scope: "project", discussionId } });
        }
      });
    await send("other");
    await send("d1", "22222222-2222-4222-8222-222222222222");
    expect(reads()).toBe(before);
    await send("d1");
    expect(await screen.findByText("Title a")).toBeInTheDocument();
  });
});
