/**
 * The parts of the main column of the run tab (`FRT-factory-run-tab.md`) that
 * stand around the run region: the failure view (FRT-FR-PZXM through
 * FRT-FR-TEHT) and the live output (FRT-FR-QSTC).
 */
import { useEffect, useRef } from "react";

import { stageOf } from "../../../state/graduation";
import { openingEntry, scopeOf } from "../../../state/graduation/logScopes";
import type { GraduationRun } from "../../../types";
import { LogRows, useOpenCalls } from "../../GraduationLogWindow/logRows";
import { useLogScope } from "../../GraduationLogWindow/useLogScope";

/** FRT-FR-JAYF: the four ways on. */
export interface FailureActions {
  onAnswer: (() => void) | null;
  answerReason: string | null;
  onRestart: () => void;
  onReplan: () => void;
  onAmend: (() => void) | null;
}

/**
 * FRT-FR-PZXM / FRT-FR-JAYF: the failure view. FRT-FR-XAWL: the verdicts stand in
 * the run timeline under it, so it repeats none.
 */
export function FailureView({ headline, actions }: { headline: string; actions: FailureActions }) {
  return (
    <section className="fac-run__failure" aria-label="Why the run stopped" data-testid="frt-failure">
      <p className="fac-run__headline" role="status">
        {headline}
      </p>
      <p className="t-eyebrow">What next</p>
      <div className="fac-run__next">
        <div className="fac-run__way">
          <span className="fac-run__way-name">Answer and continue</span>
          <span className="fac-run__way-line">
            {actions.answerReason ?? "The run continues from its checkpoint with your answer."}
          </span>
          <button type="button" className="btn btn--primary btn--sm" disabled={!actions.onAnswer} onClick={() => actions.onAnswer?.()}>
            Answer…
          </button>
        </div>
        <div className="fac-run__way">
          <span className="fac-run__way-name">Restart the run</span>
          <span className="fac-run__way-line">New sessions and a new pass budget. The same change request. The branch stays.</span>
          <button type="button" className="btn btn--sm" onClick={actions.onRestart}>
            Restart
          </button>
        </div>
        <div className="fac-run__way">
          <span className="fac-run__way-name">Re-plan the task</span>
          <span className="fac-run__way-line">Edit the change request. An edit of its text resets its approval.</span>
          <button type="button" className="btn btn--sm" onClick={actions.onReplan}>
            Re-plan
          </button>
        </div>
        <div className="fac-run__way">
          <span className="fac-run__way-name">Amend the HLD</span>
          <span className="fac-run__way-line">Change the cited HLD feature. The items that cite it show the change.</span>
          <button type="button" className="btn btn--sm" disabled={!actions.onAmend} onClick={() => actions.onAmend?.()}>
            Open the HLD
          </button>
        </div>
      </div>
    </section>
  );
}

/** FRT-FR-QSTC: the newest page of the current phase of the run, in the rows of the log window. */
export function LiveOutput({ run, sandbox, branch }: { run: GraduationRun; sandbox: string | null; branch: string | null }) {
  const phaseId = stageOf(run) ?? "working";
  const entry = openingEntry(run, phaseId);
  const { state } = useLogScope({ runId: run.id, phaseId, entry, query: "", runState: run.state });
  const calls = useOpenCalls();
  const body = useRef<HTMLDivElement>(null);
  const count = state.rows.length;
  // The end stays in view as rows arrive, and as the last one changes.
  const newest = state.rows[count - 1]?.updatedSequence ?? 0;
  useEffect(() => {
    const el = body.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [newest]);
  const pass = Math.max(1, run.checkpoint?.pass ?? 1);
  return (
    <section className="fac-run__live" aria-label="Live output" data-testid="frt-live">
      <div className="fac-run__live-head">
        <span className="t-eyebrow">
          Live output · pass {pass} {phaseId}
        </span>
        <span className="fac-run__live-meta">
          sandbox: {sandbox ?? "not read"}
          {branch ? ` · writes ${branch}` : ""}
        </span>
      </div>
      <div className="fac-run__live-body" ref={body}>
        {state.readError ? (
          <p className="fac-run__note">{state.readError}</p>
        ) : state.loading ? (
          <p className="fac-run__note">Reading the output…</p>
        ) : count === 0 ? (
          <p className="fac-run__note">No output yet.</p>
        ) : (
          <LogRows
            rows={state.rows}
            scope={{ runId: run.id, phaseId, pass: entry ? scopeOf(entry) : { kind: "phase" } }}
            open={calls}
          />
        )}
      </div>
    </section>
  );
}
