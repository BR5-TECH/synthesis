/**
 * The time in steps of one second, for the elapsed times on screen
 * (`../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-QUOL).
 *
 * All the callers share one timer. It runs only while something that counts is
 * on screen, so a log at rest costs nothing.
 */

import { useSyncExternalStore } from "react";

const STEP_MS = 1000;

const listeners = new Set<() => void>();
let timer: number | undefined;
let nowMs = 0;

const readClock = () => Math.floor(Date.now() / STEP_MS) * STEP_MS;

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  if (listeners.size === 1) {
    nowMs = readClock();
    timer = window.setInterval(() => {
      nowMs = readClock();
      for (const each of [...listeners]) each();
    }, STEP_MS);
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) window.clearInterval(timer);
  };
}

const idle = () => () => {};

/** The time now, which advances each second while `active`. */
export function useNow(active: boolean): number {
  return useSyncExternalStore(active ? subscribe : idle, () => {
    // With no subscriber no timer keeps the time.
    if (listeners.size === 0) nowMs = readClock();
    return nowMs;
  });
}
