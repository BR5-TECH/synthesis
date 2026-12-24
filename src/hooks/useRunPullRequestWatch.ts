/**
 * Whether a run waits, and the first read of its pull request where the GitHub
 * polling runs no timed poll (`../../specifications/core/GPP-github-polling.md`
 * GPP-FR-RHWE). The later reads are on the timer of the polling schedule.
 */

import { useEffect, useState } from "react";

import * as api from "../api";
import { errorLogCode } from "../errorLogCode";
import { onGraduationRunChanged } from "../events";
import { logDebug, logWarn } from "../logging";
import { isTerminalRun, type GraduationRun } from "../types";
import { useResyncEpoch } from "../state/resync";

/** GPP-FR-RHWE: the interval where none is stored. */
export const RUN_WATCH_DEFAULT_MS = 5 * 60_000;

/** GPP-FR-RHWE: read the pull requests of the runs alone. */
export function readRunPullRequests(): void {
  logDebug(["frontend", "remote"], "reading the pull requests of runs");
  api.watchRunPullRequests().catch((reason: unknown) => {
    logWarn(["frontend", "remote"], "the read of the pull requests did not start", {
      code: errorLogCode(reason),
    });
  });
}

/** Whether a run holds a pull request that can still change. */
function holdsPullRequest(run: GraduationRun): boolean {
  if (run.state === "waiting") return true;
  return run.pullRequest?.state === "open" && !isTerminalRun(run.state);
}

export function useRunPullRequestWatch({
  projectKey,
  contentRootEpoch,
  ready,
  scheduled,
}: {
  /** The open project, or null where the main window shows none. */
  projectKey: string | null;
  contentRootEpoch: number;
  /** The polling view was read, so `scheduled` is known. */
  ready: boolean;
  /** The timed poll runs, and reads the pull requests itself. */
  scheduled: boolean;
}): boolean {
  const [waits, setWaits] = useState(false);
  const resync = useResyncEpoch();

  useEffect(() => {
    setWaits(false);
    if (!projectKey) return;
    let cancelled = false;
    let off: (() => void) | undefined;
    /** The runs that wait, or that left `waiting` for an attempt or a rest. */
    const held = new Set<string>();
    const publish = () => {
      if (!cancelled) setWaits(held.size > 0);
    };
    void onGraduationRunChanged((payload) => {
      if (payload.state === "waiting") held.add(payload.runId);
      else if (isTerminalRun(payload.state)) held.delete(payload.runId);
      publish();
    }).then((fn) => {
      if (cancelled) fn();
      else off = fn;
    });
    api
      .listGraduationQueue()
      .then((queue) => {
        for (const run of queue?.runs ?? []) {
          if (holdsPullRequest(run)) held.add(run.id);
        }
        publish();
      })
      .catch((reason: unknown) => {
        logWarn(["frontend"], "the runs that wait could not be read", {
          code: errorLogCode(reason),
        });
      });
    return () => {
      cancelled = true;
      off?.();
    };
  }, [projectKey, contentRootEpoch, resync]);

  useEffect(() => {
    if (!projectKey || !ready || scheduled || !waits) return;
    readRunPullRequests();
  }, [projectKey, contentRootEpoch, ready, scheduled, waits]);

  return waits;
}
