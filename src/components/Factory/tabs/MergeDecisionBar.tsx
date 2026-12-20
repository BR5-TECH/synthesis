/**
 * The decision bar of the merge decision tab (`MGD-merge-decision.md`
 * MGD-FR-EYSK, MGD-FR-BDLI, MGD-FR-DQNE, MGD-FR-MWJB, MGD-FR-XSUG,
 * MGD-FR-ZQXT, MGD-FR-YUGW): the question, the fact line, the write rows of a
 * merge that reaches a submodule, the publication choice, and the actions.
 */
import { useState } from "react";

import type { MergePublication, MergeWrite } from "../../../types";
import {
  NOT_ATOMIC_LINE,
  partialFailure,
  partialLine,
  publicationOptions,
  reasonWords,
  repositoryName,
  SEND_BACK_LINE,
  writeRowLine,
} from "./mgdModel";

/** MGD-FR-XSUG / MGD-FR-YUGW: one row for each main branch that the merge writes. */
export function MergeWriteRows({ writes, taskBranch }: { writes: readonly MergeWrite[]; taskBranch: string }) {
  if (writes.length < 2) return null;
  return (
    <div className="fac-mgd__writes" role="group" aria-label="Writes to main branches" data-testid="mgd-writes">
      <ol className="fac-mgd__write-list">
        {writes.map((w, i) => (
          <li key={`${w.repository}|${w.branch}`} className="fac-mgd__write" data-state={w.state} data-testid={`mgd-write-${i + 1}`}>
            <span className="fac-mgd__write-n">{i + 1}</span>
            <span className="fac-mgd__write-name">
              Merge into {repositoryName(w)} {w.branch}
            </span>
            <span className="fac-mgd__write-line">{writeRowLine(w, taskBranch)}</span>
            {/* MGD-FR-XSUG: each row names its state: pending, merged, or failed. */}
            <span className={`badge${w.state === "merged" ? " badge--ok" : w.state === "failed" ? " badge--danger" : ""}`}>
              {w.state}
            </span>
            {w.state === "failed" && w.reason && <span className="fac-mgd__write-reason">{reasonWords(w.reason)}</span>}
          </li>
        ))}
      </ol>
      <p className="fac-mgd__atomic">{partialFailure(writes) ? partialLine(writes) : NOT_ATOMIC_LINE}</p>
    </div>
  );
}

export interface MergeDecisionBarProps {
  question: string;
  facts: string;
  base: string;
  taskBranch: string;
  writes: readonly MergeWrite[];
  publication: MergePublication;
  onPublication: (next: MergePublication) => void;
  busy: boolean;
  /** POD-FR-PVYT: the proof is saved, so it can be published. */
  canPublish: boolean;
  /** MGD-FR-EZCM: the base branch is known, so the merge can name it. */
  canMerge: boolean;
  onMerge: () => void;
  onSendBack: () => void;
  onPublish: () => void;
}

export function MergeDecisionBar({
  question,
  facts,
  base,
  taskBranch,
  writes,
  publication,
  onPublication,
  busy,
  canPublish,
  canMerge,
  onMerge,
  onSendBack,
  onPublish,
}: MergeDecisionBarProps) {
  const [confirmSendBack, setConfirmSendBack] = useState(false);
  return (
    <footer className="fac-mgd__bar" aria-label="Merge decision" data-testid="mgd-decision-bar">
      <p className="fac-mgd__question">{question}</p>
      <p className="fac-mgd__facts" data-testid="mgd-facts">
        {facts}
      </p>
      <MergeWriteRows writes={writes} taskBranch={taskBranch} />
      <div className="fac-mgd__choice" role="radiogroup" aria-label="How the merge lands">
        {publicationOptions(base).map((o) => (
          <label key={o.value} className="fac-mgd__option">
            <input
              type="radio"
              name="mgd-publication"
              checked={publication === o.value}
              onChange={() => onPublication(o.value)}
            />
            {o.label}
          </label>
        ))}
      </div>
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
          <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={() => setConfirmSendBack(true)}>
            Send back
          </button>
          <button type="button" className="btn btn--primary btn--sm" data-action="merge" disabled={busy || !canMerge} onClick={onMerge}>
            Merge into {base}
          </button>
        </div>
      )}
    </footer>
  );
}
