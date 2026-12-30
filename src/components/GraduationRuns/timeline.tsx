/**
 * The timeline: how one pass of a run leads to the next
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-LPTR through
 * RTL-FR-DARU).
 *
 * One ordered list. The earlier passes are folded to their findings, the current
 * pass is open into the steps of its work and its review, and the proof and the
 * end stand after them.
 */

import { useState, type ReactNode } from "react";

import {
  branchUpdateSentence,
  carriedInto,
  endEntryState,
  endLabel,
  hasStarted,
  entryStateLabel,
  findingsWord,
  interruptionCause,
  isLastPass,
  minutesLabel,
  openFindings,
  passSentence,
  PHASE_STAGE,
  phaseWords,
  proofEntryState,
  restsOnSpentBudget,
  reviewFindingCount,
  updatesOfPass,
  type EntryState,
  type PassView,
  type PhaseKind,
  type StepPlace,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { Icon } from "../icons";
import { passDuration } from "./passStrip";
import { ReviewBody } from "./timelineReview";
import { EntryMark, IdTags, LogControl } from "./timelineParts";
import { StepList, type TurnQuestion } from "./timelineWork";
import type { ReadSteps, Revision } from "./useSteps";

/** RTL-FR-PEZC, RTL-FR-LILR: names the header of a pass, or of one of its phases. */
export function entryKey(pass: number, phase?: PhaseKind): string {
  return phase ? `entry-${pass}-${phase}` : `entry-${pass}`;
}

export interface TimelineProps {
  run: GraduationRun;
  views: readonly PassView[];
  nowMs: number;
  /** The steps of the work turn of the current pass. */
  work: ReadSteps | null;
  revision: Revision | null;
  /** The steps of the review turn, while it works. */
  review: ReadSteps | null;
  /** RTL-FR-WLNG: the steps of the earlier passes that were opened. */
  past: ReadonlyMap<number, ReadSteps | null>;
  openPasses: ReadonlySet<number>;
  onTogglePass: (pass: number) => void;
  /** RTL-FR-LILR: the step to keep in view. */
  reveal: StepPlace | null;
  onActivateStage: (stageId: string, pass?: number | null) => void;
  /** RTL-FR-BEPU: the progress line of the current turn, or null. */
  nowLine: ReactNode;
  /** RTL-FR-DARU: the task sentence and the check state of an apply run. */
  workDetail?: ReactNode;
  reviewProfile?: string | null;
  /** RTL-FR-HJEI: the question of the run, at the phase whose turn asked. */
  question?: (TurnQuestion & { phase: PhaseKind }) | null;
  /** RTL-FR-GJAC: the proof line, and what the end of the run holds. */
  proof: ReactNode;
  end: ReactNode;
}

/** RTL-FR-HGAS: the Log control of one phase, and of one pass where it has one. */
type LogOf = (stageId: string, name: string, pass?: number) => ReactNode;

/** One entry: its mark, its header, and what stands under it. */
function Entry({
  state,
  title,
  words,
  meta,
  reveal,
  log,
  control,
  testId,
  children,
}: {
  state: EntryState;
  title: string;
  /** RTL-FR-LPTR: the state in words, where it is not the word of `state`. Null
   * where the title is the state. */
  words?: string | null;
  meta?: ReactNode;
  reveal?: string;
  log?: ReactNode;
  /** RTL-FR-NVFD: the fold of an earlier pass. */
  control?: { open: boolean; onToggle: () => void };
  testId: string;
  children?: ReactNode;
}) {
  const head = (
    <>
      <span className="run-tl__title">{title}</span>
      {words !== null && (
        <span className="run-tl__words" data-state={state}>
          {words ?? entryStateLabel(state)}
        </span>
      )}
    </>
  );
  return (
    <li className="run-tl__entry" data-state={state} data-testid={testId}>
      <EntryMark state={state} />
      <div className="run-tl__head" data-reveal={reveal}>
        {control ? (
          <button
            type="button"
            className="run-tl__toggle"
            aria-expanded={control.open}
            onClick={control.onToggle}
          >
            {control.open ? <Icon.Caret size={12} /> : <Icon.CaretRight size={12} />}
            {head}
          </button>
        ) : (
          head
        )}
        <span className="run-tl__meta">{meta}</span>
        {log}
      </div>
      <div className="run-tl__body">{children}</div>
    </li>
  );
}

/** RTL-FR-QPWG, RTL-FR-LPTR: the words of a review. */
function reviewStateWords(view: PassView): string | undefined {
  if (view.verdict === "ready") return "ready";
  if (view.verdict !== "advisory") return undefined;
  const remarks = view.raised.length + view.rechecks.filter((c) => c.status === "unresolved").length;
  return `ready, with ${remarks === 1 ? "1 remark" : `${remarks} remarks`}`;
}

/** RTL-FR-NTFC: the time since the newest steps, in words. */
function freshness(atMs: number, nowMs: number): string {
  const span = minutesLabel(atMs, nowMs);
  return span === "under 1 min" ? "updated just now" : `updated ${span} ago`;
}

/** RTL-FR-MVQK: a text of the pass record, whole, behind a disclosure. */
function RecordText({ summary, text }: { summary: string; text: string | null | undefined }) {
  if (!text?.trim()) return null;
  return (
    <details className="run-tl__disclosure">
      <summary>{summary}</summary>
      <p className="run-tl__prose">{text}</p>
    </details>
  );
}

/** RTL-FR-PDYN: the findings that the review before this pass left open. */
function CarriedIn({ run, view }: { run: GraduationRun; view: PassView }) {
  const carried = carriedInto(run, view);
  if (carried.length === 0) return null;
  return (
    <p className="run-tl__carried" data-testid="run-timeline-carried">
      <span>In from the review:</span>
      {carried.map((held) => (
        <span key={held.id} className="run-tl__tag t-meta">
          {held.id} {held.finding.severity}
        </span>
      ))}
    </p>
  );
}

/** RTL-FR-BUPD: each branch update of the pass, and the paths that conflicted. */
function BranchUpdates({ run, pass }: { run: GraduationRun; pass: number }) {
  const updates = updatesOfPass(run, pass);
  if (updates.length === 0) return null;
  return (
    <ul className="run-tl__updates" aria-label={`Branch updates of pass ${pass}`}>
      {updates.map((update, place) => (
        <li key={place} className="run-tl__note">
          {branchUpdateSentence(update)}
          {update.conflictingPaths.length > 0 && (
            <span className="run-tl__tags">
              {update.conflictingPaths.map((path) => (
                <span key={path} className="run-tl__tag run-tl__tag--path t-meta">
                  {path}
                </span>
              ))}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}

export function Timeline(props: TimelineProps) {
  const { run, views, nowMs, onActivateStage } = props;
  const words = phaseWords(run);
  const current = views[views.length - 1] ?? null;
  const proof = proofEntryState(run);
  const end = endEntryState(run, views);
  const ended = end === "done" || end === "failed" || run.state === "discarded";
  const spent = restsOnSpentBudget(run, views);
  // A run with no findings ledger counts what its last review gave.
  const standing = openFindings(run).length || (current ? reviewFindingCount(current) : 0);
  // RTL-FR-NXED: the time of a question that stands at no step.
  const askedAt = (phase: PhaseKind) => {
    const { question } = props;
    if (question?.phase !== phase || question.atMs === null || question.place) return null;
    return `asked ${minutesLabel(question.atMs, nowMs)} ago`;
  };
  const log: LogOf = (stageId, name, pass) => (
    <LogControl
      run={run}
      stageId={stageId}
      name={name}
      pass={pass}
      onActivateStage={onActivateStage}
    />
  );
  return (
    <section className="run-tl" aria-label="Passes and steps" data-testid="run-timeline">
      <h4 className="t-eyebrow run-tl__heading">Passes and steps</h4>
      <ol>
        <Entry
          state={queueState(run)}
          title="Queued"
          words={queueState(run) === "done" ? "started" : undefined}
          log={log("queued", "the queue")}
          testId="run-timeline-queued"
        />
        {views.map((view) =>
          view.current ? null : (
            <EarlierPass key={view.pass} view={view} words={words} log={log} {...props} />
          ),
        )}
        {current && (
          <Entry
            // A disclosure and a fold that the author opened stay with their pass.
            key={`work-${current.pass}`}
            state={current.work}
            title={`Pass ${current.pass} · ${words.work}`}
            meta={
              <>
                {causeOf(current, "work")}
                {askedAt("work")}
                {current.work === "working" &&
                  props.work?.atMs != null &&
                  freshness(props.work.atMs, nowMs)}
              </>
            }
            reveal={entryKey(current.pass, "work")}
            log={log(PHASE_STAGE.work, `pass ${current.pass} ${words.work}`, current.pass)}
            testId="run-timeline-work"
          >
            <CarriedIn run={run} view={current} />
            <BranchUpdates run={run} pass={current.pass} />
            {props.workDetail}
            <RecordText
              summary="What this pass was asked to do"
              text={current.record?.task}
            />
            <CurrentSteps {...props} view={current} />
          </Entry>
        )}
        {current && (
          <Entry
            key={`review-${current.pass}`}
            state={current.review}
            title={`Pass ${current.pass} · ${words.review}`}
            words={reviewStateWords(current)}
            meta={causeOf(current, "review") ?? askedAt("review")}
            reveal={entryKey(current.pass, "review")}
            log={log(PHASE_STAGE.review, `pass ${current.pass} ${words.review}`, current.pass)}
            testId="run-timeline-review"
          >
            <ReviewBody
              run={run}
              view={current}
              steps={props.review?.steps ?? null}
              nowMs={nowMs}
              profile={props.reviewProfile}
              nowLine={props.nowLine}
              question={props.question?.phase === "review" ? props.question : null}
            />
            <RecordText
              summary="What the next turn was told"
              text={current.verdict === "revise" ? current.record?.nextInstruction : null}
            />
          </Entry>
        )}
        {current && current.verdict === null && !ended && (
          <Entry
            state="waiting"
            title={
              isLastPass(run, current.pass)
                ? endLabel(run)
                : `Pass ${current.pass + 1}, or ${endLabel(run).toLowerCase()}`
            }
            words="by the verdict"
            testId="run-timeline-next"
          >
            {isLastPass(run, current.pass) && (
              <p className="run-tl__note">If the review asks again, the run comes to you.</p>
            )}
          </Entry>
        )}
        {spent && (
          <Entry
            state="question"
            title="Pass budget spent"
            testId="run-timeline-spent"
          >
            <p className="run-tl__note">
              {findingsWord(standing)} {standing === 1 ? "stands" : "stand"}. Continue gives the run
              its passes again.
            </p>
          </Entry>
        )}
        {proof && proof !== "waiting" && (
          <Entry
            state={proof}
            title="Proof of delivery"
            meta={
              proof === "stopped" && run.interruption
                ? interruptionCause(run.interruption.reason)
                : undefined
            }
            testId="run-timeline-proof"
          >
            {props.proof}
          </Entry>
        )}
        {(ended || end === "blocked") && (
          <Entry
            state={end}
            title={endLabel(run)}
            words={end === "done" ? null : run.state === "discarded" ? "discarded" : undefined}
            log={log("done", "the end")}
            testId="run-timeline-end"
          >
            {props.end}
          </Entry>
        )}
      </ol>
    </section>
  );
}

/** RTL-FR-LPTR: the queue, which a run that ended in it never left. */
function queueState(run: GraduationRun): EntryState {
  if (run.state === "queued") return "waiting";
  return hasStarted(run) ? "done" : "stopped";
}

/** RTL-FR-YXWK: the cause of a stop, at the phase that stopped. */
function causeOf(view: PassView, phase: PhaseKind): string | null {
  return view[phase] === "stopped" ? view.cause : null;
}

/** RTL-FR-NTFC, RTL-FR-EUKG: the steps of the current pass. */
function CurrentSteps({
  run,
  view,
  work,
  revision,
  nowMs,
  reveal,
  nowLine,
  question,
}: TimelineProps & { view: PassView }) {
  const live = run.state === "working";
  // RTL-FR-BEPU: with no active step, the line stands under the phase.
  const placed =
    live && work?.steps.milestones.some((m) => m.status === "in_progress" || m.items.some((i) => i.status === "in_progress"));
  const asked = question?.phase === "work" ? question : null;
  const place = asked?.place ?? null;
  const reason = work?.steps.planChange ?? revision?.planChange ?? null;
  return (
    <>
      {live && !placed && nowLine}
      {work && work.steps.revision > 1 && (
        <p className="run-tl__note" data-testid="run-timeline-revision">
          Revision {work.steps.revision}
          {reason ? `: ${reason}` : ""}
        </p>
      )}
      {work && (
        <StepList
          steps={work.steps}
          live={live}
          nowMs={nowMs}
          pass={view.pass}
          before={revision?.before ?? null}
          reveal={reveal}
          nowLine={nowLine}
          question={asked && place ? { ...asked, place } : null}
          label={`Steps of pass ${view.pass}`}
        />
      )}
      {asked && !place && asked.card}
    </>
  );
}

/** RTL-FR-CSZH, RTL-FR-NVFD: a pass before the current one. */
function EarlierPass({
  run,
  view,
  words,
  nowMs,
  past,
  openPasses,
  onTogglePass,
  reviewProfile,
  log,
}: TimelineProps & {
  view: PassView;
  words: Record<PhaseKind, string>;
  log: LogOf;
}) {
  const open = openPasses.has(view.pass);
  // RTL-FR-UHIU: a pass that was opened keeps its folds when it closes, so its
  // parts stay in the document.
  const [opened, setOpened] = useState(open);
  if (open && !opened) setOpened(true);
  const read = past.get(view.pass);
  const sentence = passSentence(view);
  const resolved = new Set(
    view.raised.filter((held) => held.status === "resolved").map((held) => held.id),
  );
  return (
    <Entry
      state={view.review}
      title={`Pass ${view.pass}`}
      words={reviewStateWords(view)}
      meta={passDuration(run, view, nowMs)}
      reveal={entryKey(view.pass)}
      control={{ open, onToggle: () => onTogglePass(view.pass) }}
      testId={`run-timeline-pass-${view.pass}`}
    >
      {sentence && <p className="run-tl__note">{sentence}</p>}
      <IdTags ids={view.raised.map((held) => held.id)} resolved={resolved} />
      {opened && (
        <div className="run-tl__opened" hidden={!open}>
          <div className="run-tl__phase">
            <span className="run-tl__phase-name">{words.work}</span>
            {log(PHASE_STAGE.work, `pass ${view.pass} ${words.work}`, view.pass)}
          </div>
          <CarriedIn run={run} view={view} />
          <BranchUpdates run={run} pass={view.pass} />
          <RecordText summary="What this pass was asked to do" text={view.record?.task} />
          {read ? (
            <StepList
              steps={read.steps}
              live={false}
              nowMs={nowMs}
              pass={view.pass}
              label={`Steps of pass ${view.pass}`}
            />
          ) : read === null ? (
            <p className="run-tl__note">The agent reported no steps in this pass.</p>
          ) : null}
          <div className="run-tl__phase" data-reveal={entryKey(view.pass, "review")}>
            <span className="run-tl__phase-name">{words.review}</span>
            {log(PHASE_STAGE.review, `pass ${view.pass} ${words.review}`, view.pass)}
          </div>
          <ReviewBody run={run} view={view} steps={null} nowMs={nowMs} profile={reviewProfile} />
          <RecordText summary="What the next turn was told" text={view.record?.nextInstruction} />
        </div>
      )}
    </Entry>
  );
}
