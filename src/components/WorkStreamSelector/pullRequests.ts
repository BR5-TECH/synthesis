/**
 * What the selector reads about the pull request of each stream
 * (`../../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-PLYQ,
 * WSS-FR-LYHH).
 *
 * A stream row reads `"get run pull request (run id)"` for the stream's newest
 * `completed` run. The hook reads when the dropdown opens and on each
 * `"graduation run changed"` event that names a run of a listed stream. A read
 * that fails keeps the last state and marks it unread. The surface never
 * invokes the refresh or the create operation of one run (WSS-FR-PLYQ);
 * `streamRefresh.ts` reads every stream at once.
 */

import { useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { onGraduationRunChanged } from "../../events";
import { errorLogCode } from "../../errorLogCode";
import { logWarn } from "../../logging";
import { hasPullRequestEnd } from "../../state/graduation";
import type { GraduationRun, RunPullRequestStatus, WorkStreamSummary } from "../../types";
import { isDoneState } from "../../types/graduation";

/** What a row knows about the pull request of its stream. */
export interface StreamPullRequest {
  /** The newest `completed` run of the stream that has a pull request end. */
  runId: string;
  /** The last answer, or null before one arrived. */
  status: RunPullRequestStatus | null;
  /** WSS-FR-LYHH: the last read failed, and `status` is what stood before it. */
  unreadable: boolean;
}

/** WSS-FR-PLYQ: the newest `completed` or `waiting` run of each stream, by stream id. */
export function newestCompletedRuns(runs: GraduationRun[]): Map<string, string> {
  const found = new Map<string, string>();
  // The project's run order is oldest first, so a later run replaces an earlier.
  for (const run of runs) {
    if (isDoneState(run.state) && hasPullRequestEnd(run)) found.set(run.streamId, run.id);
  }
  return found;
}

export function useStreamPullRequests(
  open: boolean,
  streams: WorkStreamSummary[] | null,
): Record<string, StreamPullRequest> {
  const [held, setHeld] = useState<Record<string, StreamPullRequest>>({});
  /** The newest read, so an answer of an older one changes nothing. */
  const sequence = useRef(0);
  const mounted = useRef(true);
  const runIds = useRef<Map<string, string>>(new Map());
  const streamIds = (streams ?? []).map((s) => s.stream.id).join("\n");

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    if (!open || streamIds === "") return;
    const known = new Set(streamIds.split("\n"));

    /** Read the pull request of one run, and keep the answer on its stream. */
    const readRun = (streamId: string, runId: string, mine: number) =>
      api
        .getRunPullRequest(runId)
        .then((status) => {
          if (!mounted.current || mine !== sequence.current) return;
          setHeld((now) => ({ ...now, [streamId]: { runId, status, unreadable: false } }));
        })
        .catch((reason: unknown) => {
          // The typed code alone: the text of a refusal can hold a path.
          logWarn(["frontend"], "the pull request of a stream could not be read", {
            streamId,
            runId,
            code: errorLogCode(reason),
          });
          if (!mounted.current || mine !== sequence.current) return;
          setHeld((now) => ({
            ...now,
            [streamId]: { runId, status: now[streamId]?.status ?? null, unreadable: true },
          }));
        });

    /** Find the newest `completed` run of each stream, then read each one. */
    const readAll = () => {
      const mine = ++sequence.current;
      api
        .listGraduationQueue()
        .then((queue) => {
          if (!mounted.current || mine !== sequence.current) return;
          const newest = newestCompletedRuns(queue.runs);
          runIds.current = new Map(
            [...newest].filter(([streamId]) => known.has(streamId)),
          );
          // A stream that no longer has such a run shows no state.
          setHeld((now) => {
            const next: Record<string, StreamPullRequest> = {};
            for (const [streamId, entry] of Object.entries(now)) {
              if (runIds.current.get(streamId) === entry.runId) next[streamId] = entry;
            }
            return next;
          });
          for (const [streamId, runId] of runIds.current) void readRun(streamId, runId, mine);
        })
        .catch((reason: unknown) => {
          logWarn(["frontend"], "the runs of the streams could not be read for their pull requests", {
            code: errorLogCode(reason),
          });
        });
    };
    readAll();

    // WSS-FR-LYHH: an event that names a run of a listed stream reads again.
    let live = true;
    let unlisten: (() => void) | null = null;
    void onGraduationRunChanged((payload) => {
      if (!live) return;
      const ofStream = [...runIds.current].find(([, runId]) => runId === payload.runId);
      // A run whose work is just done is not in the map yet, so such an
      // event reads the queue again to find it.
      if (ofStream || isDoneState(payload.state)) readAll();
    }).then((fn) => {
      if (live) unlisten = fn;
      else fn();
    });
    return () => {
      live = false;
      unlisten?.();
    };
  }, [open, streamIds]);

  return held;
}
