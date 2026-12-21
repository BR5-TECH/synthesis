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

import {
  isLastPass,
  openFindings,
  runFindings,
  severityLabel,
  type PassView,
  type RunFinding,
  type TurnSteps,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { Icon } from "../icons";
import { StepList } from "./timelineWork";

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

/** RTL-FR-HPTU: the steps of a review that re-check no finding. */
function otherSteps(steps: TurnSteps): TurnSteps {
  return {
    ...steps,
    milestones: steps.milestones.filter(
      (milestone) =>
        milestone.items.length === 0 ||
        milestone.items.some((item) => item.addresses.length === 0),
    ),
  };
}

/** RTL-FR-HPTU: what each verdict leads to. */
export function verdictLeadsTo(run: GraduationRun, pass: number): string {
  return isLastPass(run, pass)
    ? "If the review asks again, the run comes to you."
    : `If the review asks for a revision, the open findings go to pass ${pass + 1}.`;
}

export interface ReviewBodyProps {
  run: GraduationRun;
  view: PassView;
  /** The steps of the review turn, while it works. */
  steps: TurnSteps | null;
  nowMs: number;
  /** RTL-FR-MHOG: the review profile, where the host names one. */
  profile?: string | null;
}

export function ReviewBody({ run, view, steps, nowMs, profile }: ReviewBodyProps) {
  return (
    <>
      {profile && (
        <p className="run-tl__note" data-testid="run-timeline-review-profile">
          Review profile: {profile}
        </p>
      )}
      {view.verdict !== null ? (
        <Verdict run={run} view={view} />
      ) : view.review === "working" ? (
        <LiveReview run={run} view={view} steps={steps} nowMs={nowMs} />
      ) : (
        <NotStarted run={run} />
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

/** RTL-FR-OSCH, RTL-FR-HPTU, RTL-FR-ZMDL: a review that works. */
function LiveReview({
  run,
  view,
  steps,
  nowMs,
}: {
  run: GraduationRun;
  view: PassView;
  steps: TurnSteps | null;
  nowMs: number;
}) {
  const open = openFindings(run);
  const silent = reportsNoSteps(run);
  const others = steps ? otherSteps(steps) : null;
  return (
    <>
      {open.length > 0 && (
        <ul className="run-tl__rechecks" aria-label="Re-check of the open findings">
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
        <ul className="run-tl__rechecks" aria-label="Re-check of the open findings">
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
