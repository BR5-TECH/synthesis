/**
 * The pass strip: the passes of a run, and what is left of its budget
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-OREM through
 * RTL-FR-PEZC).
 *
 * One box for each pass up to the present one, the count of the passes that are
 * left, then the proof, then the end. A box says what it shows in words, and a
 * pass that has started is a control that opens that pass in the timeline.
 */

import {
  endEntryState,
  endLabel,
  entryStateLabel,
  findingsWord,
  hasBegun,
  minutesLabel,
  passesLeft,
  phaseWords,
  proofEntryState,
  reviewFindingCount,
  stripPasses,
  turnHasEnded,
  type EntryState,
  type PassView,
  type StepCounts,
} from "../../state/graduation";
import type { GraduationRun, RunPullRequestState } from "../../types";
import { Icon } from "../icons";

/** RTL-FR-FDNN: the Merge box that a host puts at the end. */
export interface MergeStep {
  /** Null where the merge does not wait for the author yet. */
  onOpen: (() => void) | null;
}

export interface PassStripProps {
  run: GraduationRun;
  views: readonly PassView[];
  /** RTL-FR-LNPK: the steps of the passes that are known, by pass. */
  counts: ReadonlyMap<number, StepCounts>;
  /** RTL-FR-LNPK: how far the review that works has re-checked, or null. */
  recheck: { checked: number; total: number } | null;
  nowMs: number;
  onOpenPass: (pass: number) => void;
  mergeStep?: MergeStep;
}

/** RTL-FR-FZHV: how long a pass took, or takes, in words. */
export function passDuration(run: GraduationRun, view: PassView, nowMs: number): string | null {
  const started = Date.parse(view.record?.startedAt ?? "");
  if (Number.isNaN(started)) return null;
  // A turn that waits for an answer still runs (GRU-FR-TWVA).
  const works = view.current && !turnHasEnded(run);
  const ended = Date.parse(view.record?.endedAt ?? (works ? "" : (run.updatedAt ?? "")));
  return minutesLabel(started, Number.isNaN(ended) ? nowMs : ended);
}

/** RTL-FR-LNPK: the work of a pass, in words. */
function workWords(run: GraduationRun, view: PassView, counts: StepCounts | undefined): string {
  if (view.work === "question") return "question open";
  const word = phaseWords(run).work;
  if (counts && counts.total > 0) {
    const rests = view.work !== "working" && view.work !== "done" && view.work !== "waiting";
    const state = rests ? `, ${entryStateLabel(view.work)}` : "";
    return `${word} ${counts.done}/${counts.total}${state}`;
  }
  return `${word} ${entryStateLabel(view.work)}`;
}

/** RTL-FR-LNPK: the review of a pass, in words. */
function reviewWords(
  run: GraduationRun,
  view: PassView,
  recheck: PassStripProps["recheck"],
): string {
  const word = phaseWords(run).review;
  switch (view.verdict) {
    case "ready":
      return "ready";
    case "advisory":
    case "revise":
      return findingsWord(reviewFindingCount(view));
    case null:
      break;
  }
  if (view.review === "question") return "question open";
  if (view.review === "working" && recheck && recheck.total > 0) {
    return `${word} ${recheck.checked}/${recheck.total} checked`;
  }
  return view.review === "waiting" ? `${word} next` : `${word} ${entryStateLabel(view.review)}`;
}

/** RTL-FR-PEZC: the state of a pass, in words, for the name of its box. */
function passStateWords(view: PassView): string {
  if (view.verdict === "ready" || view.verdict === "advisory") return "ready";
  return entryStateLabel(view.work === "done" ? view.review : view.work);
}

/** RTL-FR-FWCT, RTL-FR-IXYY: one part of the bar. */
function Segment({ state, grow }: { state: EntryState; grow?: number }) {
  return (
    <span className="run-strip__segment" data-state={state} style={grow ? { flexGrow: grow } : undefined} />
  );
}

/** RTL-FR-FWCT: the work part, divided by its steps while they are known. */
function WorkBar({ view, counts }: { view: PassView; counts: StepCounts | undefined }) {
  if (!view.current || !counts || counts.total === 0 || view.work === "done") {
    return (
      <span className="run-strip__part" data-part="work">
        <Segment state={view.work} />
      </span>
    );
  }
  return (
    <span className="run-strip__part" data-part="work">
      {counts.done > 0 && <Segment state="done" grow={counts.done} />}
      {/* The turn works, or stopped, also between two steps. */}
      <Segment state={view.work} grow={Math.max(1, counts.active)} />
      {counts.waiting > 0 && <Segment state="waiting" grow={counts.waiting} />}
    </span>
  );
}

export function PassStrip({
  run,
  views,
  counts,
  recheck,
  nowMs,
  onOpenPass,
  mergeStep,
}: PassStripProps) {
  const passes = stripPasses(run, views);
  const left = passesLeft(run, views);
  const proof = proofEntryState(run);
  const end = endEntryState(run, views);
  // RTL-FR-FDNN: a merge run ends with its own merge, whatever the host is, and
  // a run that failed or was discarded leaves nothing to merge.
  const merge = run.merge || end === "failed" || end === "stopped" ? undefined : mergeStep;
  return (
    <ol className="run-strip" aria-label="Passes" data-testid="run-pass-strip">
      {passes.map(({ pass, view, last }) => {
        const name = `Pass ${pass}${last ? " · last" : ""}`;
        // A pass that waits in the queue again has no record yet.
        if (!view || !hasBegun(view)) {
          return (
            <li key={`pass-${pass}`} className="run-strip__item">
              <div className="run-strip__box" data-started="false" data-testid={`run-strip-pass-${pass}`}>
                <span className="run-strip__name">{name}</span>
                <span className="run-strip__words">not started</span>
              </div>
            </li>
          );
        }
        const duration = passDuration(run, view, nowMs);
        const work = workWords(run, view, counts.get(pass));
        const review = reviewWords(run, view, recheck);
        return (
          <li key={`pass-${pass}`} className="run-strip__item">
            {/* RTL-FR-PEZC: the name of the control is what the box says. */}
            <button
              type="button"
              className="run-strip__box"
              data-started="true"
              data-current={view.current ? "true" : undefined}
              aria-current={view.current ? "step" : undefined}
              aria-label={[name, passStateWords(view), duration, work, review].filter(Boolean).join(", ")}
              data-testid={`run-strip-pass-${pass}`}
              onClick={() => onOpenPass(pass)}
            >
              <span className="run-strip__top">
                <span className="run-strip__name">{name}</span>
                {duration && <span className="run-strip__time">{duration}</span>}
              </span>
              <span className="run-strip__bar" aria-hidden="true">
                <WorkBar view={view} counts={counts.get(pass)} />
                <span className="run-strip__part" data-part="review">
                  <Segment state={view.review} />
                </span>
              </span>
              <span className="run-strip__line">
                <span className="run-strip__phase">
                  {view.work === "question" && <Icon.Diamond size={10} />}
                  {work}
                </span>
                <span className="run-strip__phase">
                  {view.review === "question" && <Icon.Diamond size={10} />}
                  {review}
                </span>
              </span>
            </button>
          </li>
        );
      })}
      {left > 0 && (
        <li className="run-strip__left" data-testid="run-strip-left">
          {left === 1 ? "1 pass left" : `${left} passes left`}
        </li>
      )}
      {proof && (
        <li className="run-strip__item">
          <div
            className="run-strip__box"
            data-started={proof === "waiting" ? "false" : "true"}
            data-state={proof}
            data-testid="run-strip-proof"
          >
            <span className="run-strip__name">Proof</span>
            <span className="run-strip__words">{proofWords(proof)}</span>
          </div>
        </li>
      )}
      <li className="run-strip__item">
        {merge ? (
          <MergeBox
            step={merge}
            reached={run.state === "completed"}
            pullRequest={run.pullRequest?.state ?? null}
          />
        ) : (
          <div
            className="run-strip__box"
            data-started={end === "waiting" ? "false" : "true"}
            data-state={end}
            data-testid="run-strip-end"
          >
            <span className="run-strip__name">{endLabel(run)}</span>
            <span className="run-strip__words">
              {endWords(run, end)}
            </span>
          </div>
        )}
      </li>
    </ol>
  );
}

function endWords(run: GraduationRun, end: EntryState): string {
  switch (end) {
    case "waiting":
      return "after a ready review";
    case "done":
      // GRU-FR-HNQE: a run that waits for its pull request is not complete.
      return run.state === "waiting"
        ? "the pull request waits"
        : "the run is complete";
    case "failed":
      return "the run failed";
    case "stopped":
      return "the run was discarded";
    default:
      return `the run is ${run.state}`;
  }
}

function proofWords(state: EntryState): string {
  switch (state) {
    case "working":
      return "making the proof";
    case "done":
      return "saved";
    case "failed":
      return "missing";
    case "stopped":
      return "stopped";
    default:
      return "after the review";
  }
}

/** FRT-FR-KFTA: the words of the Merge box, from the state of the pull request of the run. */
function mergeWords(pullRequest: RunPullRequestState | null): string {
  switch (pullRequest) {
    case "open":
      return "pull request open";
    case "merged":
      return "pull request merged";
    case "closed":
      return "pull request closed";
    case null:
      return "no pull request yet";
  }
}

/** FRT-FR-KFTA: a Factory task merges through its pull request, on GitHub. */
function MergeBox({
  step,
  reached,
  pullRequest,
}: {
  step: MergeStep;
  reached: boolean;
  pullRequest: RunPullRequestState | null;
}) {
  const merged = pullRequest === "merged";
  const inside = (
    <>
      <span className="run-strip__name">Merge</span>
      <span className="run-strip__words">{mergeWords(pullRequest)}</span>
    </>
  );
  if (!step.onOpen) {
    return (
      <div
        className="run-strip__box"
        data-started={reached || merged ? "true" : "false"}
        data-state={merged ? "done" : undefined}
        data-testid="run-strip-merge"
      >
        {inside}
      </div>
    );
  }
  return (
    <button
      type="button"
      className="run-strip__box"
      data-started="true"
      data-state={merged ? "done" : "question"}
      data-testid="run-strip-merge"
      onClick={step.onOpen}
    >
      {inside}
    </button>
  );
}
