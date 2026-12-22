/**
 * The review of one pass, as the timeline shows it
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-UUFI through
 * RTL-FR-MHOG).
 *
 * While the review works, it shows what the reviewer looked at and no result:
 * the verdict is one answer at the end of the turn (RTL-FR-OSCH). An agent wrote
 * every description, correction, note and rationale, so each one is escaped
 * plain text (RTL-FR-BJWX).
 */

import type { ReactNode } from "react";

import {
  activePlace,
  isLastPass,
  openFindings,
  proofEntryState,
  runFindings,
  severityLabel,
  type PassView,
  type RunFinding,
  type TurnSteps,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { Icon } from "../icons";
import { StepList, type TurnQuestion } from "./timelineWork";

/** RTL-FR-OSCH: what the review of a turn that works says of one finding. */
export type RecheckState = "waiting" | "checking" | "checked";

/** RTL-FR-OSCH: the state of each re-check, from the steps of the review turn. */
export function recheckState(steps: TurnSteps | null, id: string): RecheckState {
  const items = (steps?.milestones ?? [])
    .flatMap((milestone) => milestone.items)
    .filter((item) => item.addresses.includes(id));
  if (items.some((item) => item.status === "in_progress")) return "checking";
  return items.length > 0 && items.every((item) => item.status === "done") ? "checked" : "waiting";
}

/** RTL-FR-ZMDL: a protocol agent has no milestone tools, so it reports no steps. */
export function reportsNoSteps(run: GraduationRun): boolean {
  return run.liveTurn?.backend.kind === "protocol";
}

/** RTL-FR-HPTU: the steps of a review that re-check none of the `open` findings. */
function otherSteps(steps: TurnSteps, open: readonly RunFinding[]): TurnSteps {
  const rows = new Set(open.map((held) => held.id));
  return {
    ...steps,
    milestones: steps.milestones
      .map((milestone) => ({
        ...milestone,
        items: milestone.items.filter((item) => !item.addresses.some((id) => rows.has(id))),
      }))
      .filter((milestone, at) => milestone.items.length > 0 || steps.milestones[at].items.length === 0),
  };
}

/** RTL-FR-HPTU: what each verdict leads to. */
export function verdictLeadsTo(run: GraduationRun, pass: number): string {
  const proof = proofEntryState(run) === "waiting";
  const ready = proof
    ? "If the review finds the work ready, the proof of delivery is next."
    : "If the review finds the work ready, the run ends.";
  return isLastPass(run, pass)
    ? `${ready} If it asks again, the run comes to you.`
    : `${ready} If it asks for a revision, the open findings go to pass ${pass + 1}.`;
}

export interface ReviewBodyProps {
  run: GraduationRun;
  view: PassView;
  /** The steps of the review turn, while it works. */
  steps: TurnSteps | null;
  nowMs: number;
  /** RTL-FR-MHOG: the review profile, where the host names one. */
  profile?: string | null;
  /** RTL-FR-BEPU: the line that stands under the active step. */
  nowLine?: ReactNode;
  /** RTL-FR-HJEI: the question that this review asked. */
  question?: TurnQuestion | null;
}

export function ReviewBody({
  run,
  view,
  steps,
  nowMs,
  profile,
  nowLine,
  question,
}: ReviewBodyProps) {
  return (
    <>
      {profile && (
        <p className="run-tl__note" data-testid="run-timeline-review-profile">
          Review profile: {profile}
        </p>
      )}
      {view.review === "question" ? (
        <AskedReview
          live={run.state === "reviewing"}
          view={view}
          steps={steps}
          nowMs={nowMs}
          question={question ?? null}
        />
      ) : view.verdict !== null ? (
        <Verdict run={run} view={view} />
      ) : view.review === "working" ? (
        <LiveReview run={run} view={view} steps={steps} nowMs={nowMs} nowLine={nowLine} />
      ) : view.review === "waiting" ? (
        <NotStarted run={run} />
      ) : (
        <p className="run-tl__note">The review gave no verdict.</p>
      )}
    </>
  );
}

/** RTL-FR-UUFI: what the review will do. */
function NotStarted({ run }: { run: GraduationRun }) {
  const open = openFindings(run).length;
  return (
    <p className="run-tl__note">
      {open === 0
        ? "Reads all of the work."
        : `Re-checks ${open === 1 ? "1 open finding" : `${open} open findings`}, then the rest of the work.`}
    </p>
  );
}

/** RTL-FR-UUFI, RTL-FR-HJEI: a review that asked the author: its steps, and the question. */
function AskedReview({
  live,
  view,
  steps,
  nowMs,
  question,
}: {
  /** GRU-FR-TWVA: whether the turn that asked still runs. */
  live: boolean;
  view: PassView;
  steps: TurnSteps | null;
  nowMs: number;
  question: ReviewBodyProps["question"] | null;
}) {
  const place = question?.place ?? null;
  return (
    <>
      {steps && (
        <StepList
          steps={steps}
          live={live}
          nowMs={nowMs}
          pass={-view.pass}
          question={question && place ? { ...question, place } : null}
          label={`Steps of the review of pass ${view.pass}`}
        />
      )}
      {!place && question?.card}
    </>
  );
}

/** RTL-FR-OSCH, RTL-FR-HPTU, RTL-FR-ZMDL: a review that works. */
function LiveReview({
  run,
  view,
  steps,
  nowMs,
  nowLine,
}: {
  run: GraduationRun;
  view: PassView;
  steps: TurnSteps | null;
  nowMs: number;
  nowLine?: ReactNode;
}) {
  const open = openFindings(run);
  const silent = reportsNoSteps(run);
  const others = steps ? otherSteps(steps, open) : null;
  // RTL-FR-BEPU: the line stands at one place: the finding that is re-checked,
  // else the active step, else the phase.
  const checking = silent
    ? undefined
    : open.find((held) => recheckState(steps, held.id) === "checking")?.id;
  const inSteps = checking === undefined && others !== null && activePlace(others) !== null;
  return (
    <>
      {checking === undefined && !inSteps && nowLine}
      {open.length > 0 && (
        <ul aria-label="Re-check of the open findings">
          {open.map((held) => {
            const state = silent ? null : recheckState(steps, held.id);
            return (
              <li
                key={held.id}
                className="run-tl__recheck"
                data-state={state ?? undefined}
                data-testid="run-timeline-recheck"
              >
                <span className="run-tl__step-mark" data-state={markOf(state)} aria-hidden="true">
                  {state === "checked" && <Icon.Check size={14} />}
                  {state === "checking" && <span className="dot dot--live" />}
                </span>
                <span className="t-meta">{held.id}</span>
                <span className="run-tl__line-text" title={held.finding.description}>
                  {held.finding.description}
                </span>
                {state && <span className="run-tl__step-meta">{state}</span>}
                {held.id === checking && nowLine}
              </li>
            );
          })}
        </ul>
      )}
      {silent && <p className="run-tl__note">This agent reports no live steps.</p>}
      {others && others.milestones.length > 0 && (
        <StepList
          steps={others}
          live
          nowMs={nowMs}
          pass={-view.pass}
          nowLine={inSteps ? nowLine : null}
          label={`Steps of the review of pass ${view.pass}`}
        />
      )}
      <div className="run-tl__pending" data-testid="run-timeline-verdict-pending">
        <p className="run-tl__pending-head">Verdict pending</p>
        <p>
          {verdictLeadsTo(run, view.pass)} New findings show when the verdict is recorded.
        </p>
      </div>
    </>
  );
}

function markOf(state: RecheckState | null): string {
  if (state === "checked") return "done";
  return state === "checking" ? "active" : "waiting";
}

/** RTL-FR-QPWG: a review that gave its verdict. */
function Verdict({ run, view }: { run: GraduationRun; view: PassView }) {
  const known = new Map(runFindings(run).map((held) => [held.id, held]));
  const rationale = view.record?.rationale?.trim();
  return (
    <>
      {rationale && (
        <details className="run-tl__disclosure" data-testid="run-timeline-rationale">
          <summary>
            {view.verdict === "revise"
              ? "Why the review asked for a revision"
              : "Why the review found the work ready"}
          </summary>
          <p className="run-tl__prose">{rationale}</p>
        </details>
      )}
      {view.rechecks.length > 0 && (
        <ul aria-label="Re-check of the open findings">
          {view.rechecks.map((check) => {
            const resolved = check.status === "resolved";
            return (
              <li
                key={check.id}
                className="run-tl__recheck"
                data-state={check.status}
                data-testid="run-timeline-recheck"
              >
                <span
                  className="run-tl__step-mark"
                  data-state={resolved ? "done" : "unresolved"}
                  aria-hidden="true"
                >
                  {resolved ? <Icon.Check size={14} /> : <Icon.Restart size={12} />}
                </span>
                <span className="t-meta">{check.id}</span>
                <span
                  className="run-tl__line-text"
                  title={known.get(check.id)?.finding.description}
                >
                  {known.get(check.id)?.finding.description ?? ""}
                </span>
                <span className="run-tl__step-meta">{resolved ? "resolved" : "still open"}</span>
                {!resolved && check.note && <p className="run-tl__recheck-note">{check.note}</p>}
              </li>
            );
          })}
        </ul>
      )}
      {view.raised.length > 0 && (
        <ul className="run-tl__cards" aria-label={`Findings of the review of pass ${view.pass}`}>
          {view.raised.map((held) => (
            <FindingCard key={held.id} held={held} />
          ))}
        </ul>
      )}
    </>
  );
}

/** RTL-FR-OZRE: one new finding. */
function FindingCard({ held }: { held: RunFinding }) {
  const { finding } = held;
  const [first, ...others] = finding.affectedFiles ?? [];
  return (
    <li className="run-tl__card" data-testid="graduation-finding">
      <div className="run-tl__card-head">
        <span className="run-tl__tag t-meta">{held.id}</span>
        <span className="run-tl__card-title">{finding.description}</span>
        <span className="run-tl__severity" data-severity={finding.severity}>
          {severityLabel(finding.severity)}
        </span>
        {finding.kind === "plan" && <span className="run-tl__severity">about the plan</span>}
        {first && (
          <span className="run-tl__card-path t-meta" title={finding.affectedFiles.join("\n")}>
            <span aria-hidden="true">
              {first}
              {others.length > 0 ? ` +${others.length}` : ""}
            </span>
            <span className="sr-only">{finding.affectedFiles.join(", ")}</span>
          </span>
        )}
      </div>
      <p className="run-tl__correction">
        <span className="run-tl__correction-label">Correction:</span> {finding.correction}
      </p>
    </li>
  );
}
