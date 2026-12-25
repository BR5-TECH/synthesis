/**
 * The merge part of the pull request bar (`MGD-merge-decision.md` MGD-FR-JGMO,
 * MGD-FR-INYI, MGD-FR-HZNK, MGD-FR-AZOQ): the merge state in words, and
 * **Merge**, or **Merge anyway…** with its reasons.
 */
import { useEffect, useRef, useState } from "react";

import type { MergeReason, MergeState } from "../../../types";
import { furtherReasons, mergeReasonWords, mergeStateWords, mergeStop } from "./mgdModel";

/** MGD-FR-JGMO: the state and the rule. */
export function MergeStateLines({ merge }: { merge: MergeState }) {
  const more = furtherReasons(merge);
  return (
    <div className="fac-mgd__merge" data-testid="mgd-merge-state" data-state={merge.state}>
      <p className="fac-mgd__state" role="status">
        <strong>{mergeStateWords(merge)}</strong> · {merge.rule === "when_green" ? "Merges when green" : "Asks you"}
      </p>
      {more.length > 0 && (
        <ul className="fac-mgd__reasons">
          {more.map((reason) => (
            <li key={reason}>{reason}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function MergeAction({
  merge,
  busy,
  onMerge,
}: {
  /** Null while the item does not await a merge. */
  merge: MergeState | null;
  busy: boolean;
  onMerge: (head: string, accept: MergeReason[]) => Promise<void>;
}) {
  // The state that the author confirms. A new state closes the question.
  const [asked, setAsked] = useState<MergeState | null>(null);
  const key = JSON.stringify(merge);
  useEffect(() => setAsked(null), [key]);
  const confirm = useRef<HTMLButtonElement>(null);
  const action = useRef<HTMLButtonElement>(null);
  const cancelled = useRef(false);
  const cancel = () => {
    cancelled.current = true;
    setAsked(null);
  };
  useEffect(() => {
    if (asked) confirm.current?.focus();
    else if (cancelled.current) action.current?.focus();
    cancelled.current = false;
  }, [asked]);

  if (asked && asked.head) {
    const { head, reasons } = asked;
    return (
      <div
        className="fac-mgd__confirm"
        role="group"
        aria-label="Merge anyway"
        data-testid="mgd-confirm"
        onKeyDown={(e) => {
          // A key that is still held from the button before must not answer the
          // question: the author has not read it.
          if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
          if (e.key === "Escape") {
            e.preventDefault();
            cancel();
          }
        }}
      >
        <p className="fac-mgd__state">Merge it although {reasons.map(mergeReasonWords).join(", and ")}?</p>
        <button type="button" className="btn btn--ghost btn--sm" disabled={busy} onClick={cancel}>
          Cancel
        </button>
        <button
          ref={confirm}
          type="button"
          className="btn btn--danger btn--sm"
          disabled={busy}
          onClick={() => void onMerge(head, reasons.map((r) => r.code))}
        >
          Merge anyway
        </button>
      </div>
    );
  }
  const green = merge?.state === "green";
  const stop = merge ? (green ? null : mergeStop(merge)) : "The task does not wait for a merge";
  return (
    <button
      ref={action}
      type="button"
      className="btn btn--primary btn--sm"
      data-action="primary"
      data-testid="mgd-merge"
      disabled={busy || stop !== null}
      title={stop ?? undefined}
      onClick={() => {
        if (!merge?.head) return;
        if (green) void onMerge(merge.head, []);
        else setAsked(merge);
      }}
    >
      {green || !merge ? "Merge" : "Merge anyway…"}
    </button>
  );
}
