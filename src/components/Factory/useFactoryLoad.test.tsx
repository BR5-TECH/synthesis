/**
 * The loader of a Factory surface (`HLE-hld-editor.md` HLE-FR-FJSB,
 * `RMP-roadmap-proposal.md` RMP-FR-RBLK, `MGD-merge-decision.md` MGD-FR-JLTK):
 * the data of one key never shows under another key.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invokeMock(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { resetLogBufferForTest } from "../../logging";
import { useFactoryLoad } from "./useFactoryLoad";

/** A read that the test answers. */
function deferred<T>() {
  let resolve: (value: T) => void = () => {};
  let reject: (error: unknown) => void = () => {};
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  resetLogBufferForTest();
  invokeMock.mockReset();
  invokeMock.mockImplementation((cmd: string) => (cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected ${cmd}`))));
});
afterEach(cleanup);

describe("a change of key", () => {
  it("MGD-FR-JLTK, MGD-FR-VQTP: a new key shows no data of the old key while its own read is in flight", async () => {
    const reads = new Map([
      ["r1", deferred<string>()],
      ["r2", deferred<string>()],
    ]);
    const { result, rerender } = renderHook(({ id }) => useFactoryLoad("run", () => reads.get(id)!.promise, { enabled: true, key: id }), {
      initialProps: { id: "r1" },
    });
    await act(async () => reads.get("r1")!.resolve("proof of r1"));
    expect(result.current.data).toBe("proof of r1");
    rerender({ id: "r2" });
    expect(result.current.data).toBeNull();
    expect(result.current.error).toBeNull();
    await act(async () => reads.get("r2")!.resolve("proof of r2"));
    expect(result.current.data).toBe("proof of r2");
  });

  it("MGD-FR-JLTK: the error of the old key goes with its key", async () => {
    const reads = new Map([
      ["r1", deferred<string>()],
      ["r2", deferred<string>()],
    ]);
    const { result, rerender } = renderHook(({ id }) => useFactoryLoad("run", () => reads.get(id)!.promise, { enabled: true, key: id }), {
      initialProps: { id: "r1" },
    });
    await act(async () => reads.get("r1")!.reject({ code: "unknown_run", message: "The run is gone." }));
    await waitFor(() => expect(result.current.error).toBe("The run is gone."));
    rerender({ id: "r2" });
    expect(result.current.error).toBeNull();
  });

  it("HLE-FR-FJSB: an answer of the old key that lands after the change is dropped", async () => {
    const reads = new Map([
      ["r1", deferred<string>()],
      ["r2", deferred<string>()],
    ]);
    const { result, rerender } = renderHook(({ id }) => useFactoryLoad("run", () => reads.get(id)!.promise, { enabled: true, key: id }), {
      initialProps: { id: "r1" },
    });
    rerender({ id: "r2" });
    await act(async () => reads.get("r1")!.resolve("late answer of r1"));
    expect(result.current.data).toBeNull();
    await act(async () => reads.get("r2")!.resolve("proof of r2"));
    expect(result.current.data).toBe("proof of r2");
  });

  it("HLE-FR-FJSB: the same key read again keeps its data until the new answer lands", async () => {
    let read = deferred<string>();
    const { result } = renderHook(() => useFactoryLoad("state", () => read.promise, { enabled: true, key: "k" }));
    await act(async () => read.resolve("first"));
    read = deferred<string>();
    act(() => result.current.refresh());
    expect(result.current.data).toBe("first");
    await act(async () => read.resolve("second"));
    expect(result.current.data).toBe("second");
  });
});
