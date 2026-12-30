/**
 * The review of a drift check (`DRV-drift-review.md`): one kind of question in
 * each step, and one primary act. The side of the Dashboard and the tab
 * show this page with one state.
 */
import { useEffect, useRef } from "react";

import {
  askDriftFocus,
  checkNextPart,
  continueDrift,
  endDriftFocus,
  findKnownCheck,
  isDriftFocusAsked,
  openDriftStep,
  planDrift,
  refreshDrift,
  undoDifferences,
  useDrift,
  type DriftView,
} from "../../state/driftChecks";
import { openIn, positionOf, stepOf, stepsOf } from "../../state/driftRules";
import type { DriftCheck, DriftDifference } from "../../types";
import { Icon } from "../icons";
import { endOf } from "./end";
import { MissingWorkActs, MissingWorkRows } from "./MissingWork";
import { OldTextActs, OldTextRows } from "./OldText";
import { Link, NotChecked, Sentence } from "./parts";
import { useDriftStop } from "./useDriftStop";
import { useDriftSubject } from "./useDriftSubject";
import { SmallActs, SmallRows } from "./SmallCorrections";
import { leadOf, partsWords, runningWords, STEP_NAMES, titleOf } from "./words";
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
  const stop = useDriftStop(check);
  const toPlan = check?.summary.toPlan ?? 0;
  const hasNext = check !== null && !isRunning && stop !== undefined && (check.summary.parts.left > 0 || Boolean(stop?.runId));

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
  const { area } = check.summary;
  const isLast = step === steps[steps.length - 1];
  // DRV-FR-VPAJ: work is to plan, and something waits for later, here or in another step.
  // DRV-FR-AOIG: the small corrections can wait too, and the work of the other steps does not wait for them.
  const isLeft = step === "small" || check.differences.some((d) => d.state === "open" && (stepOf(d) !== step || view.later.has(d.id)));
  const offersPlan = isLast && !isRunning && toPlan > 0 && isLeft;
  const end = isAsking ? null : endOf(check, view, agent, sent !== undefined);
  const openCheck = async (found: Promise<string | null>) => {
    const id = await found;
    if (!id) return;
    askDriftFocus(id);
    onShowCheck(id);
  };
  const Rows = step === "old_text" ? OldTextRows : step === "missing_work" ? MissingWorkRows : step === "small" ? SmallRows : null;
  /** The rows of the step, without the ones that moved to Your call. */
  const own = rows.filter((d) => stepOf(d) === step).length;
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
              <li key={name} style={{ flexGrow: STEP_NAMES[name].length }}>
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
            {runningWords(check, agent)}
          </p>
        )}
        {end ? (
          <>
            <h3 className="drift__title" ref={title} tabIndex={-1}>
              {end.title}
            </h3>
            {(end.lead || stop) && (
              <p className="drift__lead">
                {[end.isKnown ? null : stop?.words, end.lead].filter(Boolean).join(" ")}
                {end.isKnown && (
                  <>
                    {" "}
                    <Link disabled={view.isBusy} onClick={() => void openCheck(findKnownCheck(checkId))}>
                      Show {check.summary.knownOpen === 1 ? "it" : "them"}
                    </Link>
                  </>
                )}
              </p>
            )}
            {end.more && <p className="drift__more">{end.more}</p>}
          </>
        ) : step === "your_call" ? (
          <>
            <QuestionHead check={check} view={view} difference={rows[0]} titleRef={title} />
            <Question key={rows[0].id} id={checkId} view={view} difference={rows[0]} onShowFile={onShowFile} />
          </>
        ) : (
          step &&
          Rows && (
            <>
              <h3 className="drift__title" ref={title} tabIndex={-1}>
                {titleOf(step, openIn(check, step))}
              </h3>
              <p className="drift__lead">
                {openIn(check, step).length > 0 && leadOf(step, area)}
                {/* DRV-FR-SHCD. */}
                {openIn(check, step).length > own && ` The first ${own} show here.`}
              </p>
              <Rows id={checkId} view={view} rows={rows} onShowFile={onShowFile} />
            </>
          )
        )}
        {/* DRV-FR-WSFY: the steps show nothing of it. */}
        {end?.more !== undefined && <NotChecked parts={check.parts} />}
      </div>
      <footer className="drift__foot">
        {view.failed && (
          <p className="drift-refusal" role="alert">
            {view.failed}
          </p>
        )}
        {view.last && view.planning !== "sending" && (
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
          {isAsking && step === "small" && <SmallActs id={checkId} view={view} />}
          {isAsking && step === "your_call" && <QuestionActs key={rows[0].id} id={checkId} view={view} difference={rows[0]} />}
          {(offersPlan || end?.plans) && plan(isAsking ? "ghost" : "primary")}
          {end && hasNext && (
            <>
              <button
                type="button"
                className={`btn btn--${offersPlan || end.plans ? "default" : "primary"}`}
                disabled={view.isBusy}
                onClick={() => void (stop?.runId ? continueDrift(checkId, stop.runId) : openCheck(checkNextPart(checkId)))}
              >
                {stop?.runId ? "Continue" : "Check the next part"}
              </button>
              <span className="drift__note">{partsWords(check.summary, agent)}</span>
            </>
          )}
        </div>
      </footer>
    </div>
  );
}

/** Above this count of characters, a question has more than two lines in the size of a title. */
const LONG_QUESTION = 85;

/** DRV-FR-JBEV: the position, the question, and the statement. */
function QuestionHead({ check, view, difference, titleRef }: { check: DriftCheck; view: DriftView; difference: DriftDifference; titleRef: React.RefObject<HTMLHeadingElement | null> }) {
  const { at, of } = positionOf(check, difference.id, view.later);
  return (
    <>
      <p className="drift__of">
        Question {at} of {of}
      </p>
      <h3 className="drift__title" data-long={difference.question.length > LONG_QUESTION || undefined} ref={titleRef} tabIndex={-1}>
        <Sentence>{difference.question}</Sentence>
      </h3>
      <p className="drift__lead">
        <Sentence>{difference.statement}</Sentence>
      </p>
    </>
  );
}
