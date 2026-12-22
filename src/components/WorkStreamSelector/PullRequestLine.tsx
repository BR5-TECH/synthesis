/**
 * What a stream row says about the pull request of its runs
 * (`../../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-PLYQ,
 * WSS-FR-RKNV, WSS-FR-PXYB, WSS-FR-PWJM, WSS-FR-KUHU, WSS-FR-LYHH,
 * WSS-FR-AWRS, WSS-FR-RWLB).
 *
 * Every state stands in words and in a status region, so a change is announced
 * and no state rests on colour alone. The row acts on no run and on no pull
 * request: its one control is **Open in Runs…**, where a run is read and where
 * **Create pull request** and **Refresh pull request** stand.
 */

import {
  pullRequestAfterword,
  pullRequestRowLine,
  pushOnlyRowLine,
} from "../../state/graduation";
import type { WorkStreamSummary } from "../../types";
import type { StreamPullRequest } from "./pullRequests";

/**
 * WSS-FR-PWJM: why the stream of a merged pull request is still listed. The
 * application tries the removal again at the next read of the pull request.
 */
export function removalHoldWords(summary: WorkStreamSummary): string {
  if (summary.stream.busyRunId) return "A run holds the stream, so the removal waits.";
  if (summary.queuedRunCount > 0) return "Runs are queued on the stream, so the removal waits.";
  return "The removal is refused for now, and it tries again at the next read.";
}

export function PullRequestLine({
  summary,
  entry,
  onOpenRun,
}: {
  summary: WorkStreamSummary;
  /** The newest read of the stream's newest `completed` run, if it has one. */
  entry: StreamPullRequest | undefined;
  onOpenRun: (runId: string) => void;
}) {
  const { stream } = summary;
  const pullRequest = entry?.status?.pullRequest ?? null;
  const note = entry?.status?.prNote ?? null;
  const target = entry?.status?.targetBranch || stream.baseBranch;
  // WSS-FR-RKNV: a stream with no `completed` run names its base branch as the
  // target of its pull requests and shows no state.
  const showsState = Boolean(pullRequest || note);
  return (
    <div className="stream-select__pull-request" data-testid={`stream-pr-${stream.id}`}>
      {pullRequest ? (
        <p
          className={
            pullRequest.state === "open" ? "stream-select__meta" : "stream-select__meta t-muted"
          }
          role="status"
          data-testid={`stream-pr-state-${stream.id}`}
        >
          {[`${pullRequestRowLine(pullRequest, target)}.`, pullRequestAfterword(pullRequest.state)]
            .filter(Boolean)
            .join(" ")}
        </p>
      ) : note ? (
        <p
          className="stream-select__meta"
          role="status"
          data-testid={`stream-pr-note-${stream.id}`}
        >
          {pushOnlyRowLine(note, target)}
        </p>
      ) : (
        <p
          className="stream-select__meta t-muted"
          data-testid={`stream-pr-target-${stream.id}`}
        >
          Pull request target: {target}
        </p>
      )}
      {/* WSS-FR-PWJM: the stream stays while the removal is refused. */}
      {pullRequest?.state === "merged" && (
        <p
          className="stream-select__meta t-muted"
          role="status"
          data-testid={`stream-pr-removal-${stream.id}`}
        >
          {removalHoldWords(summary)}
        </p>
      )}
      {/* WSS-FR-LYHH: a read that failed keeps the last state and says so. */}
      {entry?.unreadable && (
        <p
          className="stream-select__meta t-muted"
          role="status"
          data-testid={`stream-pr-unreadable-${stream.id}`}
        >
          The state of the pull request could not be read.
        </p>
      )}
      {/* WSS-FR-AWRS: a row that shows a state or a note offers Open in Runs…. */}
      {showsState && entry && (
        <div className="stream-select__row-actions">
          <button
            type="button"
            className="btn btn--ghost btn--sm"
            data-testid={`stream-pr-open-run-${stream.id}`}
            aria-label={`Open the run of ${stream.name} in Runs`}
            onClick={() => onOpenRun(entry.runId)}
          >
            Open in Runs…
          </button>
        </div>
      )}
    </div>
  );
}
