/** The step **Your call** (`DRV-drift-review.md` DRV-FR-JBEV to DRV-FR-BCEY). */
import { useEffect, useRef, useState, type FormEvent } from "react";

import { decideDifferences, type DriftView } from "../../state/driftChecks";
import type { DriftDecision, DriftDifference } from "../../types";
import { AgentMark } from "../Dashboard/AgentMark";
import { Refusal, ShowSays } from "./parts";
import { doneWords } from "./words";

const answer = (id: string, difference: DriftDifference, decision: DriftDecision, reason?: string) =>
  void decideDifferences(id, [{ difference, answer: decision, reason }], doneWords);

export function Question({ id, view, difference, onShowFile }: { id: string; view: DriftView; difference: DriftDifference; onShowFile: (path: string) => void }) {
  const { answers, recommended } = difference;
  const refusal = view.refused.get(difference.id);
  return (
    <>
      <div className="drift-answers">
        {(["built", "design"] as const).map((key) => (
          <button key={key} type="button" className="drift-answer" disabled={view.isBusy} onClick={() => answer(id, difference, key)}>
            <b>{answers[key].label}</b>
            <span>{answers[key].consequence}</span>
          </button>
        ))}
      </div>
      {refusal && <Refusal difference={difference} refusal={refusal} onShowFile={onShowFile} />}
      {/* DRV-FR-ZRJK. */}
      {recommended && (
        <p className="drift-lean">
          <AgentMark size={13} />
          <span>
            I lean to “{answers[recommended.answer].label}”. {recommended.reason}
          </span>
        </p>
      )}
      <div className="drift-evidence">
        <ShowSays sides={difference.sides} />
      </div>
    </>
  );
}

/** DRV-FR-BCEY. */
export function QuestionActs({ id, view, difference }: { id: string; view: DriftView; difference: DriftDifference }) {
  const [isKeeping, setIsKeeping] = useState(false);
  const [reason, setReason] = useState("");
  const both = useRef<HTMLButtonElement>(null);
  const isBack = useRef(false);
  useEffect(() => {
    if (!isKeeping && isBack.current) both.current?.focus();
    isBack.current = false;
  }, [isKeeping]);
  if (isKeeping) {
    const close = () => {
      isBack.current = true;
      setIsKeeping(false);
    };
    return (
      <form
        className="drift-keep"
        onSubmit={(e: FormEvent) => {
          e.preventDefault();
          answer(id, difference, "keep", reason.trim());
        }}
        onKeyDown={(e) => {
          if (e.key !== "Escape") return;
          // The key closes the form, and not the side.
          e.preventDefault();
          e.stopPropagation();
          close();
        }}
      >
        <label>
          <span>Why can both stay? You can leave this empty.</span>
          <input className="input" autoFocus value={reason} onChange={(e) => setReason(e.target.value)} />
        </label>
        <button type="submit" className="btn btn--primary" disabled={view.isBusy}>
          Keep both
        </button>
        <button type="button" className="btn btn--ghost" onClick={close}>
          Cancel
        </button>
      </form>
    );
  }
  return (
    <span className="drift__quiet">
      <button type="button" className="btn btn--ghost" disabled={view.isBusy} onClick={() => answer(id, difference, "later")}>
        Decide later
      </button>
      <button type="button" className="btn btn--ghost" ref={both} disabled={view.isBusy} onClick={() => setIsKeeping(true)}>
        Both can stay…
      </button>
    </span>
  );
}
