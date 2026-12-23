/**
 * What a stream run's region says about its pull request
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-KWNI,
 * GRU-FR-IMYZ, GRU-FR-UUPT, GRU-FR-DLMZ, GRU-FR-MJKP, GRU-FR-UFPW,
 * GRU-FR-RSNM, GRU-FR-DSAJ, GRU-FR-MLPX, GRU-FR-NRUK).
 *
 * The hook reads `"get run pull request (run id)"` when the run is selected and
 * on each `"graduation run changed"` event that names it. A read that fails
 * leaves the lines as they were. Each line is a status region, so a change of
 * state is announced in words. **Create pull request** and **Refresh pull
 * request** stand in the action row (`actionRow.tsx`).
 */

import { useEffect, useState } from "react";

import * as api from "../../api";
import { onGraduationRunChanged } from "../../events";
import { errorLogCode } from "../../errorLogCode";
import { logWarn } from "../../logging";
import {
  hasPullRequestEnd,
  pullRequestAfterword,
  pullRequestLine,
  pushOnlyLine,
  targetBranchLine,
} from "../../state/graduation";
import { isWorkDone, type GraduationRun, type RunPullRequestStatus } from "../../types";

export interface RunPullRequestRead {
  /** The run with the target branch, pull request and note of the last read laid over it. */
  shown: GraduationRun;
  /** GRU-FR-MLPX: the last read of this run failed. */
  unreadable: boolean;
  /** GRU-FR-QHZO: take the answer of a create or a refresh as the state. */
  apply: (status: RunPullRequestStatus) => void;
}

export function useRunPullRequest(run: GraduationRun): RunPullRequestRead {
  const enabled = hasPullRequestEnd(run);
  const runId = run.id;
  const [held, setHeld] = useState<{ runId: string; status: RunPullRequestStatus } | null>(null);
  const [failedFor, setFailedFor] = useState<string | null>(null);

  useEffect(() => {
    if (!enabled) return undefined;
    let cancelled = false;
    /** The newest read, so an answer of an older one changes nothing. */
    let newest = 0;
    const read = () => {
      const mine = ++newest;
      api
        .getRunPullRequest(runId)
        .then((status) => {
          if (cancelled || mine !== newest) return;
          setHeld({ runId, status });
          setFailedFor(null);
        })
        .catch((reason: unknown) => {
          // The typed code alone: the text of a refusal can hold a path.
          logWarn(["frontend"], "the pull request of a run could not be read", {
            runId,
            code: errorLogCode(reason),
          });
          if (cancelled || mine !== newest) return;
          setFailedFor(runId);
        });
    };
    read();
    let unlisten: (() => void) | null = null;
    void onGraduationRunChanged((payload) => {
      if (payload.runId === runId) read();
    }).then((off) => {
      if (cancelled) off();
      else unlisten = off;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [runId, enabled]);

  const status = held && held.runId === runId ? held.status : null;
  const shown: GraduationRun = status
    ? {
        ...run,
        targetBranch: status.targetBranch,
        pullRequest: status.pullRequest,
        prNote: status.prNote,
      }
    : run;
  return {
    shown,
    unreadable: enabled && failedFor === runId,
    apply: (next) => setHeld({ runId, status: next }),
  };
}

/** GRU-FR-DLMZ: when the state was last read, as a local date and time. */
function readAt(iso: string): string {
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? iso : at.toLocaleString();
}

/**
 * GRU-FR-KWNI / GRU-FR-DLMZ / GRU-FR-UFPW / GRU-FR-RSNM: the target branch line
 * in every state, and, for a run whose work is done, the pull request line, the
 * push-only line, or the statement that no pull request exists yet.
 */
export function RunPullRequestLines({
  run,
  unreadable,
}: {
  /** The run as `useRunPullRequest` shows it. */
  run: GraduationRun;
  unreadable: boolean;
}) {
  if (!hasPullRequestEnd(run)) return null;
  const target = run.targetBranch;
  const pullRequest = run.pullRequest ?? null;
  const note = run.prNote ?? null;
  // A run that works on its pull request again keeps its lines.
  const shows = isWorkDone(run) || pullRequest !== null;
  return (
    <div className="graduation__pull-request" data-testid="graduation-pull-request-lines">
      {target && (
        <p className="t-meta" role="status" data-testid="graduation-target-branch">
          {targetBranchLine(target)}
        </p>
      )}
      {shows && pullRequest && (
        <div role="status" data-testid="graduation-pull-request">
          <p className="graduation__outcome">
            {pullRequestLine(pullRequest)}.{" "}
            <span className="t-meta" data-testid="graduation-pull-request-url">
              {pullRequest.url}
            </span>
          </p>
          <p className="t-meta" data-testid="graduation-pull-request-read">
            State read{" "}
            <time dateTime={pullRequest.stateCheckedAt}>{readAt(pullRequest.stateCheckedAt)}</time>.
          </p>
          {pullRequestAfterword(pullRequest.state) && (
            <p className="t-meta" data-testid="graduation-pull-request-after">
              {pullRequestAfterword(pullRequest.state)}
            </p>
          )}
        </div>
      )}
      {shows && !pullRequest && note && (
        <p
          className="graduation__warning"
          role="status"
          data-testid="graduation-push-only"
        >
          {pushOnlyLine(note)}
        </p>
      )}
      {shows && !pullRequest && !note && (
        <p className="t-meta" role="status" data-testid="graduation-pull-request-none">
          No pull request exists yet.
        </p>
      )}
      {/* GRU-FR-MLPX: a read that failed leaves the line as it was. */}
      {unreadable && (
        <p className="t-meta" role="status" data-testid="graduation-pull-request-unreadable">
          The state of the pull request could not be read.
        </p>
      )}
    </div>
  );
}
