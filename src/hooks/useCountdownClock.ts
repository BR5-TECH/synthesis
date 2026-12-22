/**
 * A clock for a count of whole minutes left until one or more instants
 * (`../../specifications/ui/GRU-graduation-runs.md` GRU-FR-APOD,
 * `../../specifications/ui/GEA-graduation-escalation-answering.md`
 * GEA-FR-EZLF, `../../specifications/ui/INB-decision-inbox.md` INB-FR-FBQS).
 *
 * The hook gives the time to count from, and renders again each time the
 * whole minutes left to one of the instants change. It sets no timer when no
 * instant is in the future.
 */

import { useEffect, useState } from "react";

const MS_PER_MINUTE = 60_000;

/** The delay until the count of whole minutes left to `untilMs` changes. */
function delayToNextMinute(untilMs: number, nowMs: number): number | null {
  const remaining = untilMs - nowMs;
  if (remaining <= 0) return null;
  return remaining % MS_PER_MINUTE || MS_PER_MINUTE;
}

/**
 * The time in milliseconds to count the minutes left from. `untils` holds
 * RFC 3339 instants. An absent or unreadable instant is ignored.
 */
export function useCountdownClock(untils: readonly (string | null | undefined)[]): number {
  // One string, so a new array with the same instants keeps the timer.
  const key = untils.filter(Boolean).join("|");
  /** The last tick, and the instants it was read for. */
  const [tick, setTick] = useState(() => ({ key, nowMs: Date.now() }));

  useEffect(() => {
    const targets = key
      .split("|")
      .map((until) => Date.parse(until))
      .filter((ms) => !Number.isNaN(ms));
    if (targets.length === 0) return undefined;
    let timer: number | undefined;
    const step = () => {
      const current = Date.now();
      setTick({ key, nowMs: current });
      const delays = targets
        .map((untilMs) => delayToNextMinute(untilMs, current))
        .filter((delay): delay is number => delay !== null);
      if (delays.length === 0) return;
      timer = window.setTimeout(step, Math.min(...delays));
    };
    step();
    return () => window.clearTimeout(timer);
  }, [key]);

  // A tick read for other instants is old, so the first render with new
  // instants reads the time itself and shows no count from that old tick.
  return tick.key === key ? tick.nowMs : Date.now();
}
