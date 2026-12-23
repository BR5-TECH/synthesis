/**
 * The three icon actions of a stream row
 * (`../../../specifications/ui/WSS-work-stream-selector.md` WSS-FR-TKMB,
 * WSS-FR-LRFG, WSS-FR-KHGP, WSS-FR-HZVQ, WSS-FR-EPCH, WSS-FR-ALEU).
 *
 * An unavailable action stays in place, so the actions of two rows stand in one
 * column. It is `aria-disabled` and not `disabled`: it keeps its tooltip and
 * takes the focus, and both give the reason.
 */

import type { ReactNode } from "react";

import { openPullRequestReason } from "../../state/openPullRequests";
import type { PullRequestSummary, WorkStreamSummary } from "../../types";
import { canUpdateStream } from "../../types";
import { Icon } from "../icons";
import { Tooltip } from "../Tooltip";
import { comparable } from "./rowWords";

export function RowActions({
  summary,
  openPullRequest,
  readingStack,
  onCreatePullRequest,
  onUpdate,
  onDelete,
}: {
  summary: WorkStreamSummary;
  /** WSS-FR-OBZK: the open pull request whose head is the stream's branch. */
  openPullRequest: PullRequestSummary | null;
  /** WSS-FR-ALEU: the stack of the stream's branch is being read. */
  readingStack: boolean;
  onCreatePullRequest: () => void;
  onUpdate: () => void;
  onDelete: () => void;
}) {
  const id = summary.stream.id;
  return (
    <div className="stream-select__acts">
      <RowAction
        label={readingStack ? "Reading the stack…" : "Create a PR"}
        testId={`stream-create-pr-${id}`}
        reason={createPullRequestReason(summary, openPullRequest)}
        busy={readingStack}
        onActivate={onCreatePullRequest}
      >
        {readingStack ? <Icon.Refresh size={13} /> : <Icon.GitPull size={13} />}
      </RowAction>
      <RowAction
        label="Update stream"
        testId={`stream-update-${id}`}
        reason={updateReason(summary)}
        onActivate={onUpdate}
      >
        <Icon.PullDown size={13} />
      </RowAction>
      <RowAction label="Delete stream" testId={`stream-delete-${id}`} onActivate={onDelete}>
        <Icon.Trash size={13} />
      </RowAction>
    </div>
  );
}

function RowAction({
  label,
  testId,
  reason,
  busy = false,
  onActivate,
  children,
}: {
  label: string;
  testId: string;
  /** Why the action is unavailable, in words. Absent, it is available. */
  reason?: string;
  busy?: boolean;
  onActivate: () => void;
  children: ReactNode;
}) {
  const reasonId = `${testId}-reason`;
  return (
    <Tooltip
      label={label}
      side="below"
      floating
      content={
        reason ? (
          <>
            {label}
            <span className="stream-select__tip-reason">{reason}</span>
          </>
        ) : undefined
      }
    >
      {(aria) => (
        <>
          <button
            type="button"
            className="btn btn--ghost btn--icon btn--sm stream-select__act"
            aria-label={aria["aria-label"]}
            aria-describedby={reason ? reasonId : undefined}
            aria-disabled={reason ? true : undefined}
            aria-busy={busy || undefined}
            data-testid={testId}
            onClick={() => {
              if (reason || busy) return;
              onActivate();
            }}
          >
            {children}
          </button>
          {reason && (
            <span id={reasonId} className="sr-only">
              {reason}
            </span>
          )}
        </>
      )}
    </Tooltip>
  );
}

/** WSS-FR-EPCH / WSS-FR-OBZK: why **Create a PR** is unavailable. */
function createPullRequestReason(
  summary: WorkStreamSummary,
  openPullRequest: PullRequestSummary | null,
): string | undefined {
  if (openPullRequest) return openPullRequestReason(openPullRequest);
  if (!comparable(summary)) return notComparable(summary);
  if (summary.aheadOfBase > 0) return undefined;
  return `Nothing to propose: this stream holds no commit that ${summary.stream.baseBranch} lacks.`;
}

/** WSS-FR-HZVQ: why **Update stream** is unavailable. */
function updateReason(summary: WorkStreamSummary): string | undefined {
  if (canUpdateStream(summary)) return undefined;
  if (summary.queuedRunCount > 0) return "Runs are queued on this stream.";
  if (!comparable(summary)) return notComparable(summary);
  return `This stream is up to date with ${summary.stream.baseBranch}.`;
}

/** WSS-FR-FUHC: the stream's branch or its base branch could not be read. */
function notComparable({ stream }: WorkStreamSummary): string {
  return `This stream cannot be compared with ${stream.baseBranch}.`;
}
