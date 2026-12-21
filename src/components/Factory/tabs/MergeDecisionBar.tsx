/**
 * The pull request bar of the merge decision tab (`MGD-merge-decision.md`
 * MGD-FR-EYSK, MGD-FR-IACG, MGD-FR-DQNE, MGD-FR-ANGW, MGD-FR-MJJU,
 * MGD-FR-EKHS, MGD-FR-EAYS, MGD-FR-MWJB): the state of the pull request in
 * words, the fact line, and the actions. No control of the bar merges a branch.
 */
import { useState } from "react";

import type { PullRequestNote, RunPullRequest } from "../../../types";
import { barStatement, CLOSED_LINE, noteWords, NO_PULL_REQUEST_REASON, SEND_BACK_LINE } from "./mgdModel";

export interface MergeDecisionBarProps {
  pullRequest: RunPullRequest | null;
  note: PullRequestNote | null;
  facts: string;
  /** MGD-FR-EAYS: the words of a pull request that merged, or null. */
  mergedLine: string | null;
  /** MGD-FR-ANGW: the read of the state failed, so the last state stays. */
  readFailed: string | null;
  busy: boolean;
  /** POD-FR-PVYT: the proof is saved, so it can be published. */
  canPublish: boolean;
  /** MGD-FR-MWJB: the task can be sent back. Not where its pull request merged. */
  canSendBack: boolean;
  onOpenPullRequest: (url: string) => void;
  onCreate: () => void;
  onRefresh: () => void;
  onSendBack: () => void;
  onPublish: () => void;
}

export function MergeDecisionBar({
  pullRequest,
  note,
  facts,
  mergedLine,
  readFailed,
  busy,
  canPublish,
  canSendBack,
  onOpenPullRequest,
  onCreate,
  onRefresh,
  onSendBack,
  onPublish,
}: MergeDecisionBarProps) {
  const [confirmSendBack, setConfirmSendBack] = useState(false);
  const state = pullRequest?.state ?? null;
  // MGD-FR-EKHS: a pull request that closed offers Create pull request as its primary action.
  const createPrimary = state === "closed";
  // MGD-FR-DQNE: Open pull request is disabled with its reason while the task has no pull request.
  const noPullRequest = pullRequest === null;
  return (
    <footer className="fac-mgd__bar" aria-label="Pull request" data-testid="mgd-decision-bar">
      <p className="fac-mgd__question" data-testid="mgd-statement">
        {pullRequest ? (
          <>
            Pull request{" "}
            {/* MGD-FR-IACG: the number is a link that opens the pull request in the system browser. */}
            <button
              type="button"
              className="fac-mgd__number"
              data-testid="mgd-pr-link"
              onClick={() => onOpenPullRequest(pullRequest.url)}
            >
              #{pullRequest.number}
            </button>{" "}
            is {state}
          </>
        ) : (
          barStatement(null)
        )}
      </p>
      <p className="fac-mgd__facts" data-testid="mgd-facts">
        {facts}
      </p>
      {state === "merged" && mergedLine && (
        <p className="fac-mgd__state" role="status" data-testid="mgd-merged">
          {mergedLine}
        </p>
      )}
      {state === "closed" && (
        <p className="fac-mgd__state" role="status" data-testid="mgd-closed">
          {CLOSED_LINE}
        </p>
      )}
      {/* MGD-FR-MJJU: the reason of a run that made no pull request. */}
      {note && (
        <div className="fac-mgd__note" data-testid="mgd-note">
          <p className="fac-mgd__state">{noteWords(note)}</p>
          {state === null && (
            <button type="button" className="btn btn--sm" disabled={busy} onClick={onCreate} data-testid="mgd-create">
              Create pull request
            </button>
          )}
        </div>
      )}
      {readFailed && (
        <p className="fac-mgd__state" role="status" data-testid="mgd-read-failed">
          {readFailed}
        </p>
      )}
      {noPullRequest && !note && (
        <p className="fac-mgd__state" id="mgd-no-pr-reason" data-testid="mgd-no-pr">
          {NO_PULL_REQUEST_REASON}
        </p>
      )}
      {confirmSendBack ? (
        <div className="fac-mgd__confirm" role="group" aria-label="Send back" data-testid="mgd-send-back-confirm">
          <p className="fac-mgd__confirm-line">{SEND_BACK_LINE}</p>
          <button type="button" className="btn btn--ghost btn--sm" onClick={() => setConfirmSendBack(false)}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary btn--sm"
            disabled={busy}
            onClick={() => {
              setConfirmSendBack(false);
              onSendBack();
            }}
          >
            Send back
          </button>
        </div>
      ) : (
        <div className="fac-mgd__actions">
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy || !canPublish} onClick={onPublish}>
            Publish proof to Pages
          </button>
          {/* MGD-FR-EAYS: a merged pull request leaves Open pull request and Publish proof alone. */}
          {state !== "merged" && canSendBack && (
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setConfirmSendBack(true)}>
              Send back
            </button>
          )}
          {state !== "merged" && (
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onRefresh}>
              Read state now
            </button>
          )}
          {createPrimary ? (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              data-action="primary"
              disabled={busy}
              onClick={onCreate}
            >
              Create pull request
            </button>
          ) : (
            <button
              type="button"
              className="btn btn--primary btn--sm"
              data-action="primary"
              disabled={busy || noPullRequest}
              aria-describedby={noPullRequest && !note ? "mgd-no-pr-reason" : undefined}
              title={noPullRequest ? NO_PULL_REQUEST_REASON : undefined}
              onClick={() => pullRequest && onOpenPullRequest(pullRequest.url)}
            >
              Open pull request
            </button>
          )}
        </div>
      )}
    </footer>
  );
}
