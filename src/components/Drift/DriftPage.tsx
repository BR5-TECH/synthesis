/**
 * The review of a drift check (`DRV-drift-review.md`): three steps, one kind of
 * question in each, and one primary act. The side of the Dashboard and the tab
 * show this page with one state.
 */
import { useEffect, useRef } from "react";

import {
  askDriftFocus,
  checkNextPart,
  endDriftFocus,
  isDriftFocusAsked,
  openDriftStep,
  planDrift,
  refreshDrift,
  undoDifferences,
  useDrift,
  type DriftView,
} from "../../state/driftChecks";
import { openIn, openTotal, positionOf, stepsOf } from "../../state/driftRules";
import type { DriftCheck, DriftDifference } from "../../types";
import { Icon } from "../icons";
import { endOf } from "./end";
import { MissingWorkActs, MissingWorkRows } from "./MissingWork";
import { OldTextActs, OldTextRows } from "./OldText";
import { Link } from "./parts";
import { useDriftSubject } from "./useDriftSubject";
import { LEADS, notCheckedWords, partsWords, runningWords, STEP_NAMES, titleOf } from "./words";
import { Question, QuestionActs } from "./YourCall";

export interface DriftPageProps {
  checkId: string;
  /** The nickname of the default agent. */
  agent: string;
  /** DRV-FR-ZKWM: the page stands beside the composer. It counts the messages that were sent. */
  sent?: number;
  /** DRV-FR-KMMA: show a file with its edits. */
  onShowFile: (path: string) => void;
  /** DRV-FR-TJEM: show the page of another check. */
  onShowCheck: (checkId: string) => void;
}

const goesOn = ({ summary }: DriftCheck) => summary.state === "waiting" || summary.state === "running";

export function DriftPage({ checkId, agent, sent, onShowFile, onShowCheck }: DriftPageProps) {
  const view = useDrift(checkId);
  const { check, step, moved } = view;
  const title = useRef<HTMLHeadingElement>(null);
  const isRead = check !== null;

  // DRV-FR-VWEJ: after an act, and when the author opens the page.
  const seen = useRef(moved);
  useEffect(() => {
    if (!isRead || (seen.current === moved && !isDriftFocusAsked(checkId))) return;
    seen.current = moved;
    title.current?.focus();
    title.current?.scrollIntoView?.({ block: "nearest" });
    if (document.activeElement === title.current) endDriftFocus();
  }, [moved, isRead, checkId]);

  const rows = view.shown.map((id) => check?.differences.find((d) => d.id === id)).filter((d): d is DriftDifference => d !== undefined);
  const isAsking = step !== null && rows.length > 0;
  const subject = !isAsking ? null : step === "your_call" ? rows[0] : (rows.find((d) => d.id === view.openId) ?? null);
  useDriftSubject(checkId, subject, sent);

  const isRunning = check !== null && goesOn(check);
  const toPlan = check?.summary.toPlan ?? 0;
  // DRV-FR-ZFRP: the end of a check that has work to plan.
  const plansNow = check !== null && !isRunning && openTotal(check) === 0 && toPlan > 0 && view.planning === "idle" && !view.isBusy;
  useEffect(() => {
    if (plansNow) void planDrift(checkId);
  }, [plansNow, checkId]);
  const hasNext = check !== null && !isRunning && check.summary.parts.left > 0;

  if (!check) {
    return (
      <div className="drift" data-testid="drift-page">
        {view.error ? (
          <p className="drift__wait" role="alert">
            The check could not be read. {view.error} <Link onClick={() => void refreshDrift(checkId)}>Try again</Link>
          </p>
        ) : (
          <p className="drift__wait" role="status">
            Reading the check…
          </p>
        )}
      </div>
    );
  }

  const steps = stepsOf(check);
  const isLast = step === steps[steps.length - 1];
  // DRV-FR-VPAJ: work is to plan, and something waits for later, here or in another step.
  const isLeft = check.differences.some((d) => d.state === "open" && (d.kind !== step || view.later.has(d.id)));
  const offersPlan = isLast && !isRunning && toPlan > 0 && isLeft;
  const end = isAsking ? null : endOf(check, view, agent, sent !== undefined);
  const next = async () => {
    const id = await checkNextPart(checkId);
    if (!id) return;
    askDriftFocus(id);
    onShowCheck(id);
  };
  const lines = notCheckedWords(check.parts);
  /** The rows of the step, without the ones that moved to Your call. */
  const own = rows.filter((d) => d.kind === step).length;
  const plan = (kind: "primary" | "ghost") => (
    <button type="button" className={`btn btn--${kind}`} disabled={view.isBusy || view.planning === "sending"} onClick={() => void planDrift(checkId)}>
      Plan the work
    </button>
  );

  return (
    <div className="drift" data-takes-focus data-testid="drift-page">
      {steps.length > 0 && (
        <ol className="drift-steps" aria-label="Steps">
          {steps.map((name) => {
            const open = openIn(check, name).length;
            return (
              <li key={name}>
                <button type="button" aria-current={name === step ? "step" : undefined} data-done={open === 0 || undefined} onClick={() => openDriftStep(checkId, name)}>
                  {open === 0 && <Icon.Check size={12} aria-hidden="true" />}
                  {STEP_NAMES[name]}
                  <span className="sr-only">{open === 0 ? ", done" : `, ${open} open`}</span>
                </button>
              </li>
            );
          })}
        </ol>
      )}
      <div className="drift__body">
        {isRunning && (
          <p className="drift__now" role="status">
            {runningWords(check)}
          </p>
        )}
        {end ? (
          <>
            <h3 className="drift__title" ref={title} tabIndex={-1}>
              {end.title}
            </h3>
            {end.lead && <p className="drift__lead">{end.lead}</p>}
          </>
        ) : step === "your_call" ? (
          <>
            <QuestionHead check={check} view={view} difference={rows[0]} titleRef={title} />
            <Question key={rows[0].id} id={checkId} view={view} difference={rows[0]} onShowFile={onShowFile} />
          </>
        ) : (
          step && (
            <>
              <h3 className="drift__title" ref={title} tabIndex={-1}>
                {titleOf(step, openIn(check, step).length)}
              </h3>
              <p className="drift__lead">
                {openIn(check, step).length > 0 && LEADS[step]}
                {/* DRV-FR-SHCD. */}
                {openIn(check, step).length > own && ` The first ${own} show here.`}
              </p>
              {step === "old_text" ? (
                <OldTextRows id={checkId} view={view} rows={rows} onShowFile={onShowFile} />
              ) : (
                <MissingWorkRows id={checkId} view={view} rows={rows} onShowFile={onShowFile} />
              )}
            </>
          )
        )}
        {/* DRV-FR-WSFY. */}
        {lines.length > 0 && (
          <ul className="drift__left" aria-label="Not checked">
            {lines.map((line, i) => (
              <li key={i}>{line}</li>
            ))}
          </ul>
        )}
      </div>
      <footer className="drift__foot">
        {view.failed && (
          <p className="drift-refusal" role="alert">
            {view.failed}
          </p>
        )}
        {view.last && (
          <p className="drift__done" role="status">
            {view.last.words}{" "}
            <Link disabled={view.isBusy} onClick={() => void undoDifferences(checkId, view.last!)}>
              Undo
            </Link>
          </p>
        )}
        <div className="drift__acts">
          {isAsking && step === "old_text" && <OldTextActs id={checkId} view={view} />}
          {isAsking && step === "missing_work" && <MissingWorkActs id={checkId} view={view} />}
          {isAsking && step === "your_call" && <QuestionActs key={rows[0].id} id={checkId} view={view} difference={rows[0]} />}
          {(offersPlan || end?.plans) && plan(isAsking ? "ghost" : "primary")}
          {end && hasNext && (
            <>
              <button type="button" className={`btn btn--${offersPlan || end.plans ? "default" : "primary"}`} disabled={view.isBusy} onClick={() => void next()}>
                Check the next part
              </button>
              <span className="drift__note">{partsWords(check.summary)}</span>
            </>
          )}
        </div>
      </footer>
    </div>
  );
}

/** DRV-FR-JBEV: the position, the question, and the statement. */
function QuestionHead({ check, view, difference, titleRef }: { check: DriftCheck; view: DriftView; difference: DriftDifference; titleRef: React.RefObject<HTMLHeadingElement | null> }) {
  const { at, of } = positionOf(check, difference.id, view.later);
  return (
    <>
      <p className="drift__of">
        Question {at} of {of}
      </p>
      <h3 className="drift__title" ref={titleRef} tabIndex={-1}>
        {difference.question}
      </h3>
      <p className="drift__lead">{difference.statement}</p>
    </>
  );
}
