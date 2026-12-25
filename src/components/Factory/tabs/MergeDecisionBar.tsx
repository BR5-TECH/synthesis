/**
 * The pull request bar of the merge decision tab (`MGD-merge-decision.md`
 * MGD-FR-EYSK, MGD-FR-IACG, MGD-FR-DQNE, MGD-FR-ANGW, MGD-FR-MJJU,
 * MGD-FR-EKHS, MGD-FR-EAYS, MGD-FR-MWJB): the state of the pull request in
 * words, the fact line, the merge state, and the actions. **Merge** merges the
 * pull request on GitHub, and no branch on this machine.
 */
import { useEffect, useRef, useState } from "react";

import type { BehaviorCheck, MergeReason, MergeState, PullRequestNote, RunPullRequest } from "../../../types";
import { BehaviorList } from "./BehaviorList";
import { MergeAction, MergeStateLines } from "./MergeAction";
import { barStatement, CLOSED_LINE, noteWords, NO_PULL_REQUEST_REASON } from "./mgdModel";
import { SendBackForm } from "./SendBackForm";

export interface MergeDecisionBarProps {
  pullRequest: RunPullRequest | null;
  note: PullRequestNote | null;
  facts: string;
  /** MGD-FR-LZFV: what the review found for each behavior. */
  behaviors?: readonly BehaviorCheck[];
  /** MGD-FR-XKAW: what assisted work does with the run, or null. */
  assistLine?: string | null;
  /** MGD-FR-JGMO: the merge state of the task, or null where it awaits no merge. */
  merge?: MergeState | null;
  /** MGD-FR-AZOQ: why the last merge was refused. */
  mergeRefusal?: string | null;
  /** MGD-FR-INYI, MGD-FR-HZNK. */
  onMerge: (head: string, accept: MergeReason[]) => Promise<void>;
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
  /** MGD-FR-MWJB: send the task back with the text of the author. Answers whether a run started. */
  onSendBack: (instruction: string) => Promise<boolean>;
  onPublish: () => void;
}

export function MergeDecisionBar({
  pullRequest,
  note,
  facts,
  behaviors = [],
  assistLine = null,
  merge = null,
  mergeRefusal = null,
  onMerge,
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
  const [asking, setAsking] = useState(false);
  const sendBackRef = useRef<HTMLButtonElement>(null);
  // MGD-FR-QHTL: Cancel gives the focus back to Send back, which stands again after the render.
  const [cancelled, setCancelled] = useState(0);
  useEffect(() => {
    if (cancelled > 0) sendBackRef.current?.focus();
  }, [cancelled]);
  const state = pullRequest?.state ?? null;
  // MGD-FR-EKHS: a pull request that closed offers Create pull request as its primary action.
  const createPrimary = state === "closed";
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
      <BehaviorList behaviors={behaviors} />
      {state === "open" && merge && <MergeStateLines merge={merge} />}
      {mergeRefusal && (
        <p className="fac-mgd__refusal" role="alert" data-testid="mgd-merge-refusal">
          {mergeRefusal}
        </p>
      )}
      {assistLine && (
        <p className="fac-mgd__state" role="status" data-testid="mgd-assist">
          {assistLine}
        </p>
      )}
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
      {asking && canSendBack && state !== "merged" ? (
        <SendBackForm
          busy={busy}
          onSend={async (instruction) => {
            const started = await onSendBack(instruction);
            if (started) setAsking(false);
            return started;
          }}
          onCancel={() => {
            setAsking(false);
            setCancelled((n) => n + 1);
          }}
        />
      ) : (
        <div className="fac-mgd__actions">
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy || !canPublish} onClick={onPublish}>
            Publish proof to Pages
          </button>
          {/* MGD-FR-EAYS: a merged pull request leaves Open pull request and Publish proof alone. */}
          {state !== "merged" && canSendBack && (
            <button type="button" className="btn btn--ghost btn--sm" ref={sendBackRef} disabled={busy} onClick={() => setAsking(true)}>
              Send back
            </button>
          )}
          {state !== "merged" && (
            <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={onRefresh}>
              Read state now
            </button>
          )}
          {/* MGD-FR-DQNE: disabled with its reason while the task has no pull request. */}
          <button
            type="button"
            className="btn btn--sm"
            disabled={busy || noPullRequest}
            aria-describedby={noPullRequest && !note ? "mgd-no-pr-reason" : undefined}
            title={noPullRequest ? NO_PULL_REQUEST_REASON : undefined}
            onClick={() => pullRequest && onOpenPullRequest(pullRequest.url)}
          >
            Open pull request
          </button>
          {createPrimary && (
            <button type="button" className="btn btn--primary btn--sm" data-action="primary" disabled={busy} onClick={onCreate}>
              Create pull request
            </button>
          )}
          {(state === "open" || noPullRequest) && <MergeAction merge={noPullRequest ? null : merge} busy={busy} onMerge={onMerge} />}
        </div>
      )}
    </footer>
  );
}
