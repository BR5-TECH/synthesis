/**
 * A record whose first read of its file failed (`EDT-editor.md` EDT-FR-BBJK,
 * EDT-FR-SRAH): no route writes it, and closing its tab drops it.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock("../logging", () => ({
  logDebug: vi.fn(),
  logInfo: vi.fn(),
  logWarn: vi.fn(),
  logError: vi.fn(),
  flushLogs: vi.fn(),
}));

import { EditSessionStore, neverRead } from "./editSessions";
import { readFailureKind } from "../hooks/useArtifactDocument";

const ID = "data.csv";

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation(async (cmd: string) => {
    if (cmd === "save_artifact_contents") return { checksum: "ck-saved" };
    return Promise.reject(new Error(`unexpected invoke ${cmd}`));
  });
});

/** The record a failed first load leaves, with a buffer typed over it anyway. */
function unreadableStore(): EditSessionStore {
  const store = new EditSessionStore();
  store.ensure(ID);
  store.update(ID, { error: "invalid utf-8", loaded: true });
  store.ensure(ID).buffer = "typed over nothing";
  store.update(ID, { dirty: true });
  return store;
}

const saves = () => invokeMock.mock.calls.filter(([cmd]) => cmd === "save_artifact_contents");

describe("a record that never read its file", () => {
  it("EDT-FR-BBJK: is reported as never read until a load is adopted", () => {
    const store = unreadableStore();
    expect(neverRead(store.get(ID)!)).toBe(true);
    store.adoptLoad(ID, "a,b\n", "ck1");
    expect(neverRead(store.get(ID)!)).toBe(false);
  });

  it("EDT-FR-SRAH: a flush and an explicit Save both skip it without a write", async () => {
    const store = unreadableStore();
    expect(await store.flush(ID)).toEqual({ ok: true });
    expect(await store.flush(ID, { force: true })).toEqual({ ok: true });
    expect(saves()).toHaveLength(0);
  });

  it("EDT-FR-SRAH: the rest after an edit writes nothing", async () => {
    vi.useFakeTimers();
    try {
      const store = unreadableStore();
      store.noteEdit(ID);
      await vi.runAllTimersAsync();
      expect(saves()).toHaveLength(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("EDT-FR-SRAH: once a load is adopted, the write goes through", async () => {
    const store = unreadableStore();
    store.adoptLoad(ID, "a,b\n", "ck1");
    store.ensure(ID).buffer = "a,b,c\n";
    store.update(ID, { dirty: true });
    expect(await store.flush(ID)).toEqual({ ok: true });
    expect(saves()).toHaveLength(1);
    expect(saves()[0][1]).toMatchObject({ body: "a,b,c\n" });
  });

  it("EDT-FR-SRAH: a failed read after an adopted one keeps the buffer writable", async () => {
    const store = new EditSessionStore();
    store.adoptLoad(ID, "a,b\n", "ck1");
    store.update(ID, { error: "io error", loaded: true });
    store.ensure(ID).buffer = "a,b,c\n";
    store.update(ID, { dirty: true });
    expect(await store.flush(ID)).toEqual({ ok: true });
    expect(saves()).toHaveLength(1);
  });

  it("EDT-FR-BBJK: closing its tab drops the record, so the next open is a first load", () => {
    const store = unreadableStore();
    store.openTab(ID);
    store.setFind(ID, { form: "find", query: "x" });
    store.closeTab(ID);
    expect(store.get(ID)).toBeUndefined();
  });
});

describe("the logged kind of a failed read", () => {
  it("EDT-FR-BBJK: keeps the leading words and never the path", () => {
    expect(readFailureKind("invalid utf-8 at /Users/a/b.md: bad byte")).toBe("invalid utf-8");
    expect(readFailureKind("file not found: /Users/a/b.md")).toBe("file not found");
    expect(readFailureKind("path ../x escapes root /Users/a")).toBe("other");
    expect(readFailureKind(new TypeError("x"))).toBe("TypeError");
    expect(readFailureKind(42)).toBe("number");
  });
});
