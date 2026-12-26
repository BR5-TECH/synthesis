/** The loader of one part of the Dashboard (`DSH-dashboard.md` DSH-FR-17 to DSH-FR-19). */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) => (cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected ${cmd}`))),
}));

import { resetLogBufferForTest } from "../logging";
import { useWidget } from "./dashboardWidget";

beforeEach(() => resetLogBufferForTest());
afterEach(cleanup);

/** A loader whose answers the test gives, one for each call. */
function part() {
  const waiting: { resolve: (value: string) => void; reject: (reason: unknown) => void }[] = [];
  const load = () => new Promise<string>((resolve, reject) => waiting.push({ resolve, reject }));
  const { result } = renderHook(() => useWidget<string>("timeline", load));
  const read = () => act(() => result.current.refresh());
  const settle = (at: number, how: "resolve" | "reject", value: string) => act(async () => waiting[at][how](value));
  return { read, settle, reset: () => act(() => result.current.reset()), state: () => result.current.state };
}

it("DSH-FR-19: an earlier answer that returns after a later one is discarded", async () => {
  const p = part();
  p.read();
  p.read();
  await p.settle(1, "resolve", "new");
  await p.settle(0, "resolve", "old");
  expect(p.state()).toEqual({ data: "new", error: null, loading: false, stale: false });
});

it("DSH-FR-19: a change of the project discards each answer that is on its way", async () => {
  const p = part();
  p.read();
  p.reset();
  await p.settle(0, "resolve", "of the project before");
  expect(p.state()).toMatchObject({ data: null, loading: true });
});

it("DSH-FR-18: a part that showed data keeps it until a read succeeds", async () => {
  const p = part();
  p.read();
  await p.settle(0, "resolve", "first");
  p.read();
  expect(p.state()).toMatchObject({ data: "first", stale: true });
  await p.settle(1, "reject", "io_failed");
  expect(p.state()).toMatchObject({ data: "first", error: "io_failed" });
  p.read();
  await p.settle(2, "resolve", "second");
  expect(p.state()).toEqual({ data: "second", error: null, loading: false, stale: false });
});
