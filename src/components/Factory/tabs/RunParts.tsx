/**
 * The parts of the main column of the run tab (`FRT-factory-run-tab.md`): the
 * pass strip (FRT-FR-KFTA), the failure view (FRT-FR-PZXM through
 * FRT-FR-TEHT), and the live output (FRT-FR-QSTC).
 */
import { useEffect, useRef } from "react";

import { stageOf } from "../../../state/graduation";
import { openingEntry } from "../../../state/graduation/logScopes";
import type { GraduationRun } from "../../../types";
import { LogRows } from "../../GraduationLogWindow/viewport";
import { useLogScope } from "../../GraduationLogWindow/useLogScope";
import { passStrip, verdictRows } from "./frtModel";

/**
 * FRT-FR-KFTA: one step for each pass, then Review, Proof, and Merge, each in
 * words. MGD-FR-WNWC: where the task waits for a merge, the Merge step opens
 * the merge decision tab.
 */
export function PassStrip({ run, onMerge }: { run: GraduationRun; onMerge?: () => void }) {
  return (
    <ol className="fac-run__strip" aria-label="Passes" data-testid="frt-strip">
      {passStrip(run).map((step) =>
        step.key === "merge" && onMerge ? (
          <li key={step.key} className="fac-run__step" data-state={step.state}>
            <button type="button" className="fac-run__step-open" onClick={onMerge} data-testid="frt-merge-step">
              <span className="fac-run__step-name">{step.name}</span>
              <span className="fac-run__step-words">{step.words}</span>
            </button>
          </li>
        ) : (
          <li key={step.key} className="fac-run__step" data-state={step.state}>
            <span className="fac-run__step-name">{step.name}</span>
            <span className="fac-run__step-words">{step.words}</span>
          </li>
        ),
      )}
    </ol>
  );
}

/** FRT-FR-JAYF: the four ways on. */
export interface FailureActions {
  onAnswer: (() => void) | null;
  answerReason: string | null;
  onRestart: () => void;
  onReplan: () => void;
  onAmend: (() => void) | null;
}

/** FRT-FR-PZXM / FRT-FR-XAWL / FRT-FR-JAYF: the failure view. */
export function FailureView({
  run,
  headline,
  reviewProfile,
  actions,
}: {
  run: GraduationRun;
  headline: string;
  reviewProfile: string;
  actions: FailureActions;
}) {
  const verdicts = verdictRows(run);
  return (
    <section className="fac-run__failure" aria-label="Why the run stopped" data-testid="frt-failure">
      <p className="fac-run__headline" role="status">
        {headline}
      </p>
      <p className="t-eyebrow">Review verdicts</p>
      {verdicts.length === 0 ? (
        <p className="fac-run__note">No review gave a verdict.</p>
      ) : (
        <ul className="fac-run__verdicts">
          {verdicts.map((v) => (
            <li key={v.pass} className="fac-run__verdict" data-testid={`frt-verdict-${v.pass}`}>
              <span className="badge">pass {v.pass}</span>
              <span className="fac-run__verdict-text">
                {v.verdict} · {v.findings} {v.findings === 1 ? "finding" : "findings"}
                {v.first ? ` · ${v.first}` : ""}
              </span>
              <span className="fac-run__verdict-profile">{reviewProfile}</span>
            </li>
          ))}
        </ul>
      )}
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

/** FRT-FR-QSTC: the newest page of the current stage of the run, through the log rendering of GRU. */
export function LiveOutput({ run, sandbox, branch }: { run: GraduationRun; sandbox: string | null; branch: string | null }) {
  const phaseId = stageOf(run) ?? "working";
  const entry = openingEntry(run, phaseId);
  const { state } = useLogScope({ runId: run.id, phaseId, entry, query: "" });
  const body = useRef<HTMLDivElement>(null);
  const count = state.entries.length;
  useEffect(() => {
    const el = body.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [count]);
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
          <LogRows entries={state.entries} />
        )}
      </div>
    </section>
  );
}
