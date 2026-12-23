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
import { RowLine } from "./RowLine";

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
  // WSS-FR-RKNV: a stream with no `completed` run shows no pull request line.
  if (!entry) return null;
  const { stream } = summary;
  const pullRequest = entry.status?.pullRequest ?? null;
  const note = entry.status?.prNote ?? null;
  // WSS-FR-PLYQ: the target stands on the row only where it is not the base
  // branch, which the facts line already names.
  const runTarget = entry.status?.targetBranch;
  const target = runTarget && runTarget !== stream.baseBranch ? runTarget : null;
  // WSS-FR-AWRS: a row that shows a state or a note offers Open in Runs….
  const openInRuns = (
    <button
      type="button"
      className="stream-select__link"
      data-testid={`stream-pr-open-run-${stream.id}`}
      aria-label={`Open the run of ${stream.name} in Runs`}
      onClick={() => onOpenRun(entry.runId)}
    >
      Open in Runs…
    </button>
  );
  return (
    <>
      {pullRequest ? (
        <RowLine testId={`stream-pr-state-${stream.id}`} action={openInRuns}>
          {[pullRequestRowLine(pullRequest, target), pullRequestAfterword(pullRequest.state)]
            .filter(Boolean)
            .join(". ")}
        </RowLine>
      ) : note ? (
        <RowLine testId={`stream-pr-note-${stream.id}`} action={openInRuns}>
          {pushOnlyRowLine(note, target)}
        </RowLine>
      ) : null}
      {/* WSS-FR-PWJM: the stream stays while the removal is refused. */}
      {pullRequest?.state === "merged" && (
        <RowLine testId={`stream-pr-removal-${stream.id}`}>{removalHoldWords(summary)}</RowLine>
      )}
      {/* WSS-FR-LYHH: a read that failed keeps the last state and says so. */}
      {entry.unreadable && (
        <RowLine testId={`stream-pr-unreadable-${stream.id}`}>
          The state of the pull request could not be read.
        </RowLine>
      )}
    </>
  );
}
