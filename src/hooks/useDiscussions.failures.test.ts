// @vitest-environment jsdom
/**
 * A failed read of a conversation's discussions and a failed stop of an agent
 * turn, as the discussion hooks report them (`CMT-comments.md` CMT-FR-ESNG,
 * CMT-FR-ZZSU, `CTA-comment-agent-turns.md` CTA-FR-ESAQ).
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
type Handler = (event: { payload: unknown }) => void;
const listeners = new Map<string, Handler[]>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, cb: Handler) => {
    listeners.set(name, [...(listeners.get(name) ?? []), cb]);
    return () => {
      listeners.set(name, (listeners.get(name) ?? []).filter((h) => h !== cb));
    };
  },
}));

function emitTurn(record: AgentTurn) {
  act(() => {
    for (const handler of listeners.get("agent-turn-state-changed") ?? []) handler({ payload: record });
  });
}

/** A stop whose answer the test gives, so an event can land while it is out. */
function holdCancel(): { reject: (e: Error) => void } {
  const held = { reject: (_e: Error) => {} };
  invokeMock.mockImplementation((cmd: string) =>
    cmd === "cancel_agent_turn"
      ? new Promise((_, reject) => (held.reject = reject))
      : route(cmd),
  );
  return held;
}

import { flushLogs, resetLogBufferForTest } from "../logging";
import { resetAgentRegistry } from "../state/agentRegistry";
import { clearConversationThreads } from "../state/conversationThreads";
import {
  clearAllDiscussionSessions,
  getDiscussionSession,
  hasTurnEnded,
  mergeDiscussionTurn,
  setDiscussionTurns,
} from "../state/discussionSession";
import { resetToasts, visibleToasts } from "../state/toasts";
import { AGENT_STOP_FAILED_KEY, AGENT_STOP_FAILED_TEXT } from "../state/agentTurnToasts";
import { otherCommand } from "../test/invokeMocks";
import { discussion, comment, HUMAN, DRAFT } from "../test/draftDiscussionFixtures";
import { makeThread, turn } from "../test/editorAgentsFixtures";
import { artifactCommentOrigin, draftDiscussionOrigin } from "../test/origins";
import type { AgentTurn, Discussion } from "../types";
import { useComments } from "./useComments";
import { useDiscussionRuntime } from "./useDiscussionRuntime";
import { useDiscussions } from "./useDiscussions";

const TARGET = { kind: "draft", draftId: DRAFT } as const;

interface Backend {
  /** What `list_discussions` answers, in order; an Error rejects. */
  lists: (Discussion[] | Error)[];
  turns: AgentTurn[];
  /** What `cancel_agent_turn` answers: an Error rejects. */
  cancel: Error | null;
}

let backend: Backend;

function route(cmd: string): Promise<unknown> {
  switch (cmd) {
    case "list_discussions": {
      const next = backend.lists.length > 1 ? backend.lists.shift()! : backend.lists[0];
      return next instanceof Error ? Promise.reject(next) : Promise.resolve(next);
    }
    case "list_agent_turns":
      return Promise.resolve(backend.turns);
    case "list_project_agents":
    case "list_recoverable_agent_turn_failures":
    case "list_agent_turn_image_notices":
      return Promise.resolve([]);
    case "resolve_comment_author_identity":
      return Promise.resolve(HUMAN);
    case "cancel_agent_turn":
      return backend.cancel ? Promise.reject(backend.cancel) : Promise.resolve(null);
    default:
      return otherCommand(cmd);
  }
}

/** Waits until the hook sent the stop, so a rejection reaches that stop. */
const cancelSent = () =>
  waitFor(() => expect(invokeMock).toHaveBeenCalledWith("cancel_agent_turn", expect.anything()));

const listCalls = () => invokeMock.mock.calls.filter((c) => c[0] === "list_discussions");

/** The records with this message that the log buffer sent so far. */
function logRecords(message: string): Array<{ level: string; fields: Record<string, unknown> }> {
  flushLogs();
  return invokeMock.mock.calls
    .filter((c) => c[0] === "append_log_records")
    .flatMap((c) => (c[1] as { records: Array<Record<string, unknown>> }).records)
    .filter((r) => r.message === message) as never;
}

beforeEach(() => {
  resetLogBufferForTest();
  resetToasts();
  resetAgentRegistry();
  clearAllDiscussionSessions();
  clearConversationThreads();
  backend = { lists: [[]], turns: [], cancel: null };
  listeners.clear();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => route(cmd));
});
afterEach(() => {
  resetLogBufferForTest();
  resetToasts();
  clearAllDiscussionSessions();
  clearConversationThreads();
});

describe("useDiscussions: a failed read (CMT-FR-ESNG, ACT-FR-KWTE)", () => {
  it("CMT-FR-ESNG, ACT-FR-KWTE: a failed read is a failure, not an empty list, and it is logged", async () => {
    backend.lists = [new Error("io error: disk")];
    const { result } = renderHook(() => useDiscussions(TARGET, true));

    await waitFor(() => expect(result.current.loadFailed).toBe(true));
    expect(result.current.discussions).toEqual([]);
    const records = logRecords("discussions could not be loaded");
    expect(records).toHaveLength(1);
    expect(records[0].level).toBe("WARN");
    expect(records[0].fields).toMatchObject({ targetKind: "draft", error: "io error: disk" });
  });

  it("CMT-FR-ESNG, ACT-FR-KWTE: Retry reads again, and an answer renders as the first read would", async () => {
    const d1 = discussion("t1", [comment("c1", HUMAN, "hello")]);
    backend.lists = [new Error("io error: disk"), [d1]];
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.loadFailed).toBe(true));
    expect(listCalls()).toHaveLength(1);

    act(() => result.current.retryLoad());

    await waitFor(() => expect(result.current.loadFailed).toBe(false));
    expect(listCalls()).toHaveLength(2);
    expect(result.current.discussions.map((d) => d.thread.id)).toEqual(["t1"]);
  });

  it("CMT-FR-ESNG: a read that answers shows no failure", async () => {
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "hello")])]];
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.discussions).toHaveLength(1));
    expect(result.current.loadFailed).toBe(false);
  });
});

describe("useComments: a failed read (CMT-FR-ZZSU)", () => {
  it("CMT-FR-ZZSU: a failed read is a failure with no fragment discussion, and it is logged", async () => {
    backend.lists = [new Error("io error: disk")];
    const { result } = renderHook(() => useComments("a.md", () => "", true));

    await waitFor(() => expect(result.current.loadFailed).toBe(true));
    expect(result.current.threads).toEqual([]);
    const records = logRecords("comments could not be loaded");
    expect(records).toHaveLength(1);
    expect(records[0].level).toBe("WARN");
  });

  it("CMT-FR-ZZSU: Retry reads again, and the fragment discussions render", async () => {
    backend.lists = [new Error("io error: disk"), [makeThread()]];
    const { result } = renderHook(() => useComments("a.md", () => "", true));
    await waitFor(() => expect(result.current.loadFailed).toBe(true));

    act(() => result.current.retryLoad());

    await waitFor(() => expect(result.current.loadFailed).toBe(false));
    expect(result.current.threads.map((t) => t.thread.id)).toEqual(["t1"]);
    expect(listCalls()).toHaveLength(2);
  });
});

describe("a failed stop of an agent turn (CTA-FR-ESAQ)", () => {
  function stopToast() {
    return visibleToasts().find((t) => t.key === AGENT_STOP_FAILED_KEY);
  }

  it("CTA-FR-ESAQ: useDiscussions puts the turn back as answering, shows the Error toast, and logs", async () => {
    const running = turn({
      id: "turn-1",
      nickname: "arch",
      origin: draftDiscussionOrigin("t1", DRAFT),
      activeToolCalls: [{ id: "call-1", name: "read_file", state: "running" }] as never,
    });
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "@arch hello")])]];
    backend.turns = [running];
    backend.cancel = new Error("turn registry unavailable");
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1"]));

    await act(async () => {
      await result.current.cancelTurn("turn-1");
    });

    // The pending contribution is back, with the tool list it carried.
    expect(result.current.pendingTurns).toEqual([running]);
    expect(stopToast()).toMatchObject({ level: "Error", body: AGENT_STOP_FAILED_TEXT });
    const records = logRecords("an agent turn could not be cancelled");
    expect(records).toHaveLength(1);
    expect(records[0].level).toBe("WARN");
    expect(records[0].fields).toMatchObject({ turnId: "turn-1", error: "turn registry unavailable" });
  });

  it("CTA-FR-ESAQ: useDiscussions keeps a stop that succeeds, with no toast", async () => {
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "@arch hello")])]];
    backend.turns = [turn({ id: "turn-1", nickname: "arch", origin: draftDiscussionOrigin("t1", DRAFT) })];
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.pendingTurns).toHaveLength(1));

    await act(async () => {
      await result.current.cancelTurn("turn-1");
    });

    expect(result.current.pendingTurns).toEqual([]);
    expect(stopToast()).toBeUndefined();
  });

  it("CTA-FR-ESAQ: useDiscussions restores the turn from the host's snapshot too", async () => {
    const running = turn({ id: "turn-1", nickname: "arch", origin: draftDiscussionOrigin("t1", DRAFT) });
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "@arch hello")])]];
    backend.cancel = new Error("refused");
    const shared = { agents: [], allTurns: [running] };
    const { result } = renderHook(() => useDiscussions(TARGET, true, shared));
    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1"]));

    await act(async () => {
      await result.current.cancelTurn("turn-1");
    });

    expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1"]);
    expect(stopToast()).toBeDefined();
  });

  it("CTA-FR-ESAQ: useComments puts the turn back as answering and shows the Error toast", async () => {
    const running = turn({ id: "turn-1", nickname: "arch", origin: artifactCommentOrigin("t1") });
    backend.lists = [[makeThread()]];
    backend.turns = [running];
    backend.cancel = new Error("refused");
    const { result } = renderHook(() => useComments("a.md", () => "", true));
    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1"]));

    await act(async () => {
      await result.current.cancelTurn("turn-1");
    });

    expect(result.current.pendingTurns).toEqual([running]);
    expect(stopToast()).toMatchObject({ level: "Error", body: AGENT_STOP_FAILED_TEXT });
    expect(logRecords("an agent turn could not be cancelled").map((r) => r.level)).toEqual(["WARN"]);
  });

  it("CTA-FR-ESAQ: useDiscussions does not bring back a turn that ended while the stop was out", async () => {
    const running = turn({ id: "turn-1", nickname: "arch", origin: draftDiscussionOrigin("t1", DRAFT) });
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "@arch hello")])]];
    backend.turns = [running];
    const held = holdCancel();
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.pendingTurns).toHaveLength(1));
    await waitFor(() => expect(listeners.get("agent-turn-state-changed")?.length ?? 0).toBeGreaterThan(0));

    let stop!: Promise<void>;
    act(() => {
      stop = result.current.cancelTurn("turn-1");
    });
    emitTurn({ ...running, state: "delivered", endedAt: "2026-01-01T00:01:00Z" });
    await cancelSent();
    await act(async () => {
      held.reject(new Error("turn not running"));
      await stop;
    });

    expect(result.current.pendingTurns).toEqual([]);
    expect(stopToast()).toBeDefined();
  });

  it("CTA-FR-ESAQ: useComments does not bring back a turn that ended while the stop was out", async () => {
    const running = turn({ id: "turn-1", nickname: "arch", origin: artifactCommentOrigin("t1") });
    backend.lists = [[makeThread()]];
    backend.turns = [running];
    const held = holdCancel();
    const { result } = renderHook(() => useComments("a.md", () => "", true));
    await waitFor(() => expect(result.current.pendingTurns).toHaveLength(1));
    await waitFor(() => expect(listeners.get("agent-turn-state-changed")?.length ?? 0).toBeGreaterThan(0));

    let stop!: Promise<void>;
    act(() => {
      stop = result.current.cancelTurn("turn-1");
    });
    emitTurn({ ...running, state: "delivered", endedAt: "2026-01-01T00:01:00Z" });
    await cancelSent();
    await act(async () => {
      held.reject(new Error("turn not running"));
      await stop;
    });

    expect(result.current.pendingTurns).toEqual([]);
  });

  it("CTA-FR-ESAQ: useDiscussionRuntime puts the turn back as running and no longer ended", async () => {
    const running = turn({ id: "turn-1", nickname: "arch", origin: draftDiscussionOrigin("t1", DRAFT) });
    setDiscussionTurns("t1", [running]);
    const held = holdCancel();
    const { result } = renderHook(() => useDiscussionRuntime("t1"));
    expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1"]);

    act(() => result.current.cancelTurn("turn-1"));
    // Optimistic: the turn is gone while the stop is out.
    expect(result.current.pendingTurns).toEqual([]);

    await cancelSent();
    await act(async () => held.reject(new Error("refused")));

    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1"]));
    expect(hasTurnEnded("turn-1")).toBe(false);
    expect(stopToast()).toMatchObject({ level: "Error", body: AGENT_STOP_FAILED_TEXT });
    const records = logRecords("an agent turn could not be cancelled");
    expect(records.map((r) => r.level)).toEqual(["WARN"]);
    expect(records[0].fields).toMatchObject({ turnId: "turn-1", error: "refused" });
  });

  it("CTA-FR-ESAQ: useDiscussions puts the turn back at its place, before a turn that started in the same second", async () => {
    const origin = draftDiscussionOrigin("t1", DRAFT);
    const first = turn({ id: "turn-1", nickname: "arch", origin, startedAt: "2026-01-01T00:00:00Z" });
    const second = turn({ id: "turn-2", nickname: "dev", origin, startedAt: "2026-01-01T00:00:00Z" });
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "@arch @dev hello")])]];
    backend.turns = [first, second];
    backend.cancel = new Error("refused");
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1", "turn-2"]));

    await act(async () => {
      await result.current.cancelTurn("turn-1");
    });

    expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1", "turn-2"]);
  });

  it("CTA-FR-ESAQ: useComments puts the turn back at its place, before a turn that started in the same second", async () => {
    const origin = artifactCommentOrigin("t1");
    const first = turn({ id: "turn-1", nickname: "arch", origin, startedAt: "2026-01-01T00:00:00Z" });
    const second = turn({ id: "turn-2", nickname: "dev", origin, startedAt: "2026-01-01T00:00:00Z" });
    backend.lists = [[makeThread()]];
    backend.turns = [first, second];
    backend.cancel = new Error("refused");
    const { result } = renderHook(() => useComments("a.md", () => "", true));
    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1", "turn-2"]));

    await act(async () => {
      await result.current.cancelTurn("turn-1");
    });

    expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1", "turn-2"]);
  });

  it("CTA-FR-ESAQ: useDiscussionRuntime puts the turn back at its place, before a turn that started in the same second", async () => {
    const origin = draftDiscussionOrigin("t1", DRAFT);
    const first = turn({ id: "turn-1", nickname: "arch", origin, startedAt: "2026-01-01T00:00:00Z" });
    const second = turn({ id: "turn-2", nickname: "dev", origin, startedAt: "2026-01-01T00:00:00Z" });
    setDiscussionTurns("t1", [first, second]);
    const held = holdCancel();
    const { result } = renderHook(() => useDiscussionRuntime("t1"));

    act(() => result.current.cancelTurn("turn-1"));
    expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-2"]);
    await cancelSent();
    await act(async () => held.reject(new Error("refused")));

    await waitFor(() => expect(result.current.pendingTurns.map((t) => t.id)).toEqual(["turn-1", "turn-2"]));
  });

  it("CTA-FR-ESAQ: useDiscussionRuntime keeps a terminal record that arrived while the stop was out", async () => {
    const running = turn({ id: "turn-1", nickname: "arch", origin: draftDiscussionOrigin("t1", DRAFT) });
    setDiscussionTurns("t1", [running]);
    const held = holdCancel();
    const { result } = renderHook(() => useDiscussionRuntime("t1"));
    act(() => result.current.cancelTurn("turn-1"));
    act(() =>
      mergeDiscussionTurn("t1", { ...running, state: "cancelled", endedAt: "2026-01-01T00:01:00Z" }),
    );

    await cancelSent();
    await act(async () => held.reject(new Error("turn not running")));

    await waitFor(() => expect(stopToast()).toBeDefined());
    expect(result.current.pendingTurns).toEqual([]);
    expect(getDiscussionSession("t1").turns).toEqual([]);
    expect(logRecords("an agent turn could not be cancelled").map((r) => r.level)).toEqual(["WARN"]);
  });

  it("CTA-FR-ESAQ: useDiscussions brings back the newest record of a turn that a running event changed while the stop was out", async () => {
    const running = turn({
      id: "turn-1",
      nickname: "arch",
      origin: draftDiscussionOrigin("t1", DRAFT),
      activeToolCalls: [{ id: "call-a", tool: "read_file", activationSeq: 1 }],
    });
    backend.lists = [[discussion("t1", [comment("c1", HUMAN, "@arch hello")])]];
    backend.turns = [running];
    const held = holdCancel();
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.pendingTurns).toHaveLength(1));
    await waitFor(() => expect(listeners.get("agent-turn-state-changed")?.length ?? 0).toBeGreaterThan(0));

    let stop!: Promise<void>;
    act(() => {
      stop = result.current.cancelTurn("turn-1");
    });
    const newer = {
      ...running,
      activeToolCalls: [{ id: "call-b", tool: "search_notes", activationSeq: 2 }],
    };
    emitTurn(newer);
    await cancelSent();
    await act(async () => {
      held.reject(new Error("refused"));
      await stop;
    });

    expect(result.current.pendingTurns).toEqual([newer]);
    expect(stopToast()).toBeDefined();
  });
});

describe("a failed read and the next target (CMT-FR-ESNG, CMT-FR-ZZSU)", () => {
  it("CMT-FR-ESNG: the failure of one target does not show for the next target while its read runs", async () => {
    let answerNext!: (list: Discussion[]) => void;
    backend.lists = [new Error("io error: disk")];
    const { result, rerender } = renderHook(({ target }) => useDiscussions(target, true), {
      initialProps: { target: TARGET as { kind: "draft"; draftId: string } },
    });
    await waitFor(() => expect(result.current.loadFailed).toBe(true));
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "list_discussions" ? new Promise((resolve) => (answerNext = resolve)) : route(cmd),
    );

    rerender({ target: { kind: "draft", draftId: "other-draft" } });

    await waitFor(() => expect(listCalls()).toHaveLength(2));
    expect(result.current.loadFailed).toBe(false);
    await act(async () => answerNext([]));
    expect(result.current.loadFailed).toBe(false);
  });

  it("CMT-FR-ZZSU: the failure of one artifact does not show for the next artifact while its read runs", async () => {
    let answerNext!: (list: Discussion[]) => void;
    backend.lists = [new Error("io error: disk")];
    const { result, rerender } = renderHook(({ id }) => useComments(id, () => "", true), {
      initialProps: { id: "a.md" },
    });
    await waitFor(() => expect(result.current.loadFailed).toBe(true));
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "list_discussions" ? new Promise((resolve) => (answerNext = resolve)) : route(cmd),
    );

    rerender({ id: "b.md" });

    await waitFor(() => expect(listCalls()).toHaveLength(2));
    expect(result.current.loadFailed).toBe(false);
    await act(async () => answerNext([]));
    expect(result.current.loadFailed).toBe(false);
  });

  it("CMT-FR-ESNG, ACT-FR-KWTE: a Retry of the same target keeps the failure until the answer", async () => {
    let answerRetry!: (list: Discussion[]) => void;
    backend.lists = [new Error("io error: disk")];
    const { result } = renderHook(() => useDiscussions(TARGET, true));
    await waitFor(() => expect(result.current.loadFailed).toBe(true));
    invokeMock.mockImplementation((cmd: string) =>
      cmd === "list_discussions" ? new Promise((resolve) => (answerRetry = resolve)) : route(cmd),
    );

    act(() => result.current.retryLoad());

    await waitFor(() => expect(listCalls()).toHaveLength(2));
    expect(result.current.loadFailed).toBe(true);
    await act(async () => answerRetry([]));
    expect(result.current.loadFailed).toBe(false);
  });
});
