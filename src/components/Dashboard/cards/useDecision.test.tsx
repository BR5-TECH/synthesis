/** One decision on a card (`DCC-decision-cards.md`). The cards themselves test a taken and a refused one. */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string) => (cmd === "append_log_records" ? Promise.resolve() : Promise.reject(new Error(`unexpected ${cmd}`))),
}));

import { resetLogBufferForTest } from "../../../logging";
import { CANCELLED, useDecision } from "./useDecision";

beforeEach(() => resetLogBufferForTest());
afterEach(cleanup);

it("DCC-FR-RYKK, DSH-FR-KZMY: an act that the author cancelled is no decision", async () => {
  const onDecided = vi.fn();
  const { result } = renderHook(() => useDecision(onDecided));
  const taken = await act(() => result.current.decide("edits", async () => CANCELLED));
  expect(taken).toBe(false);
  expect(onDecided).not.toHaveBeenCalled();
  expect(result.current).toMatchObject({ busy: false, error: null });
  expect(await act(() => result.current.decide("edits", async () => null))).toBe(true);
  expect(onDecided).toHaveBeenCalledOnce();
});
