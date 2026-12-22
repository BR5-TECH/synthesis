// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, renderHook } from "@testing-library/react";

import { minutesLeft } from "../state/graduation/liveEscalation";
import { useCountdownClock } from "./useCountdownClock";

const NOW = Date.parse("2026-09-06T09:20:00Z");

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  vi.setSystemTime(NOW);
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("useCountdownClock (GRU-FR-APOD, INB-FR-FBQS)", () => {
  it("GRU-FR-APOD: no instant in the future sets no timer", () => {
    renderHook(() => useCountdownClock([null, undefined, "not a time", "2026-09-06T09:00:00Z"]));
    expect(vi.getTimerCount()).toBe(0);
  });

  it("GRU-FR-APOD: the clock moves when the whole minutes left change, and stops at the instant", () => {
    const until = "2026-09-06T09:22:30Z";
    const { result } = renderHook(() => useCountdownClock([until]));
    expect(minutesLeft(until, result.current)).toBe(3);
    act(() => {
      vi.advanceTimersByTime(30_000);
    });
    expect(minutesLeft(until, result.current)).toBe(2);
    act(() => {
      vi.advanceTimersByTime(120_000);
    });
    expect(minutesLeft(until, result.current)).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("GRU-FR-APOD: a new instant counts from the time now, not from an old tick", () => {
    const { result, rerender } = renderHook(({ until }) => useCountdownClock([until]), {
      initialProps: { until: null as string | null },
    });
    // An hour goes by with nothing to count.
    vi.setSystemTime(NOW + 3_600_000);
    rerender({ until: "2026-09-06T10:45:00Z" });
    expect(minutesLeft("2026-09-06T10:45:00Z", result.current)).toBe(25);
  });

  it("GRU-FR-APOD: an unmount clears the timer", () => {
    const { unmount } = renderHook(() => useCountdownClock(["2026-09-06T09:45:00Z"]));
    expect(vi.getTimerCount()).toBe(1);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
});
