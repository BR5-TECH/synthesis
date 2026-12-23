/**
 * The quiet background refresh that keeps the `<default> +N` counts current
 * (`specifications/ui/UFM-update-from-main.md` UFM-FR-HLFN, UFM-FR-VPTY,
 * UFM-FR-TNPI, UFM-FR-IQFI).
 *
 * The refresh is the ordinary `"refresh worktrees and branches"`: it fetches,
 * re-reads the listing, and emits `"branches changed"`, which every reader of a
 * count listens to. It shows nothing: no toast, no line in the Git panel's
 * output area, no token picker. Each background refresh also starts the read of
 * the pull requests of the streams (UFM-FR-KWDJ).
 */
import { useEffect, useRef } from "react";

import * as api from "../api";
import { onBranchesChanged } from "../events";
import { readRunPullRequests } from "../hooks/useRunPullRequestWatch";
import { logDebug, logInfo } from "../logging";
import type { RefreshOutcome } from "../types";
import { errorCode } from "./updateFromMain";

/** UFM-FR-IQFI: the interval, a constant of the UI and no setting. */
export const REFRESH_INTERVAL_MS = 5 * 60 * 1000;

/** When the open project was last refreshed, by any route. */
let lastRefreshAt: number | null = null;
/** A refresh of this module runs. */
let inFlight: Promise<RefreshOutcome | null> | null = null;
/**
 * The project the schedule serves, counted up on each switch. A refresh that
 * ends after a switch belongs to the project before it, and marks nothing.
 */
let generation = 0;

/** Forget the last refresh and any refresh in flight. For tests. */
export function resetDefaultBranchRefreshForTest(): void {
  lastRefreshAt = null;
  inFlight = null;
  generation += 1;
}

/** UFM-FR-HLFN: a refresh by any route ran, at `now`. */
export function markRefreshed(now: number = Date.now()): void {
  lastRefreshAt = now;
}

/** UFM-FR-HLFN: whether the last refresh is at least the interval old. */
export function refreshIsDue(now: number = Date.now()): boolean {
  return lastRefreshAt === null || now - lastRefreshAt >= REFRESH_INTERVAL_MS;
}

/**
 * Run one refresh, or join the one that runs. Resolves with its outcome, or
 * `null` when it was rejected. Never throws.
 */
export function runRefresh(reason: string): Promise<RefreshOutcome | null> {
  if (inFlight) return inFlight;
  const own = generation;
  const started = api
    .refreshWorktreesAndBranches()
    .then((outcome) => {
      if (own === generation) markRefreshed();
      logInfo(["frontend", "remote"], "default branch refresh finished", {
        reason,
        remoteState: outcome.remoteState,
      });
      return outcome;
    })
    .catch((e: unknown) => {
      // UFM-FR-TNPI: a failed refresh shows nothing; it is logged.
      logDebug(["frontend", "remote"], "default branch refresh rejected", {
        reason,
        error: errorCode(e),
      });
      return null;
    })
    .finally(() => {
      if (inFlight === started) inFlight = null;
    });
  inFlight = started;
  return started;
}

/** Whether a refresh of this module runs. */
export function refreshRunning(): boolean {
  return inFlight !== null;
}

interface RefreshScheduleOptions {
  /** UFM-FR-VPTY: false outside a Git repository, and with no project open. */
  enabled: boolean;
  /** The open project. A change starts the schedule again (UFM-FR-IQFI). */
  projectKey: string;
  /** UFM-FR-VPTY: a transfer runs, so no background refresh starts. */
  transferRunning: boolean;
}

/**
 * UFM-FR-HLFN: refresh when the project opens, when the window takes focus and
 * the last refresh is old enough, and on the interval while it keeps focus.
 */
export function useDefaultBranchRefresh({
  enabled,
  projectKey,
  transferRunning,
}: RefreshScheduleOptions): void {
  const transferRef = useRef(transferRunning);
  transferRef.current = transferRunning;

  useEffect(() => {
    if (!enabled) return;
    let disposed = false;
    let timer: ReturnType<typeof setInterval> | null = null;

    const attempt = (reason: string, force: boolean) => {
      if (disposed || transferRef.current || refreshRunning()) return;
      if (!force && !refreshIsDue()) return;
      void runRefresh(reason);
      // UFM-FR-KWDJ: independent of the fetch, and of any polling setting.
      readRunPullRequests();
    };
    const startTimer = () => {
      if (timer !== null) return;
      timer = setInterval(() => attempt("interval", true), REFRESH_INTERVAL_MS);
    };
    const stopTimer = () => {
      if (timer === null) return;
      clearInterval(timer);
      timer = null;
    };
    const onFocus = () => {
      attempt("focus", false);
      startTimer();
    };
    const onBlur = () => stopTimer();

    // UFM-FR-HLFN: a project that opens is refreshed once. A refresh of the
    // project before it no longer stands in the way, and marks nothing.
    generation += 1;
    inFlight = null;
    lastRefreshAt = null;
    attempt("project open", true);
    if (document.hasFocus()) startTimer();
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);

    // A refresh of any route counts: each one emits `"branches changed"`.
    let unlisten: (() => void) | undefined;
    void onBranchesChanged(() => markRefreshed())
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);

    return () => {
      // UFM-FR-IQFI: a project switch or close stops the timer of the project.
      disposed = true;
      stopTimer();
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
      unlisten?.();
    };
  }, [enabled, projectKey]);
}
