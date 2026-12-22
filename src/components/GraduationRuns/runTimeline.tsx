/**
 * The run timeline of the selected run: the pass strip, the timeline, and the
 * side column with the ledgers
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-GIHW, RTL-FR-YTEV,
 * RTL-FR-NVFD, RTL-FR-LILR, RTL-FR-DMRK, RTL-FR-STKO).
 *
 * This component holds what the parts share: the reads, which passes are open,
 * and what a strip box or a ledger row brings into view. The host keys it by
 * run, so another run starts with none of it.
 */

import { useCallback, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";

import { logDebug } from "../../logging";
import {
  activePlace,
  askingPhase,
  conflictSteps,
  countSteps,
  openFindings,
  passViews,
  placeAddressing,
  runConflicts,
  runFindings,
  speakingSteps,
  turnHasEnded,
  type RunFinding,
  type StepCounts,
  type StepPlace,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { Icon } from "../icons";
import { bringIntoView } from "./bringIntoView";
import { ConflictsLedger } from "./conflictsLedger";
import { FindingsLedger } from "./findingsLedger";
import { PassStrip, type MergeStep } from "./passStrip";
import { ProgressText, useProgressText } from "./progressLine";
import { Timeline, entryKey } from "./timeline";
import { recheckState, reportsNoSteps } from "./timelineReview";
import { stepKey } from "./timelineWork";
import { useMinuteTick, usePastSteps, useRevision, useSteps } from "./useSteps";

export interface RunTimelineProps {
  run: GraduationRun;
  onActivateStage: (stageId: string, pass?: number | null) => void;
  /** What stands between the strip and the timeline: the steering. */
  between?: ReactNode;
  /** RTL-FR-GIHW: the path lists, after the ledgers. */
  side?: ReactNode;
  /** RTL-FR-GIHW: the Escalations log, the last part of the side column. */
  escalations?: ReactNode;
  /** RTL-FR-HJEI: the answering surface of the question that waits, or null. */
  question?: ReactNode;
  workDetail?: ReactNode;
  proof: ReactNode;
  end: ReactNode;
  mergeStep?: MergeStep;
  reviewProfile?: string | null;
}

/** RTL-FR-NKIR: names the card of the question. */
const QUESTION_KEY = "question";

/** RTL-FR-NKIR: the question that waits, in one line that leads to its card. */
function OpenQuestion({ run, onReveal }: { run: GraduationRun; onReveal: () => void }) {
  const questions = run.escalation?.questions ?? [];
  if (questions.length === 0) return null;
  const others = questions.length - 1;
  const more = others === 0 ? null : others === 1 ? "and 1 other" : `and ${others} others`;
  return (
    <button
      type="button"
      className="run-ledger__open"
      title={questions[0].question}
      aria-label={["Question open", questions[0].question, more].filter(Boolean).join(". ")}
      data-testid="run-open-question"
      onClick={onReveal}
    >
      <Icon.Diamond size={12} />
      <span className="run-ledger__text">{questions[0].question}</span>
      {more && <span className="run-ledger__meta">{more}</span>}
    </button>
  );
}

/** RTL-FR-PEZC, RTL-FR-LILR: what to bring into view, and how often asked. */
interface Target {
  key: string;
  place: StepPlace | null;
  /** RTL-FR-NVFD: a pass that closed, whose header is all there is to see. */
  closed: boolean;
  seq: number;
}

export function RunTimeline({
  run,
  onActivateStage,
  between,
  side,
  escalations,
  question,
  workDetail,
  proof,
  end,
  mergeStep,
  reviewProfile,
}: RunTimelineProps) {
  const views = useMemo(() => passViews(run), [run]);
  const current = views[views.length - 1] ?? null;
  const pass = current?.pass ?? null;
  const workTurn = useMemo(
    () => (pass === null ? null : { phaseId: "working" as const, pass }),
    [pass],
  );
  const asking = askingPhase(run);
  const reviewTurn = useMemo(
    () =>
      pass !== null && (run.state === "reviewing" || asking === "review")
        ? { phaseId: "review" as const, pass }
        : null,
    [pass, run.state, asking],
  );
  // RTL-FR-OWMG: the steps of the work turn also while the review reads it.
  const work = useSteps(run, workTurn);
  const review = useSteps(run, reviewTurn);
  const revision = useRevision(run.id, workTurn, work?.steps ?? null);
  const { past, load } = usePastSteps(run.id);
  // Read here, so the line keeps its text when the active step moves.
  const progress = useProgressText(run);
  const nowMs = useMinuteTick(!turnHasEnded(run) || asking !== null);

  const [openPasses, setOpenPasses] = useState<ReadonlySet<number>>(() => new Set());
  const [target, setTarget] = useState<Target | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const bring = useCallback((key: string, place: StepPlace | null = null, closed = false) => {
    setTarget((held) => ({ key, place, closed, seq: (held?.seq ?? 0) + 1 }));
  }, []);
  // The parts that open for the target change the layout first.
  useLayoutEffect(() => {
    if (target === null) return;
    const node = rootRef.current?.querySelector(`[data-reveal="${target.key}"]`);
    if (node) bringIntoView(node, target.closed);
  }, [target]);

  // RTL-FR-LILR: a step of the pass before means nothing in this one.
  const revealed =
    target?.place && pass !== null && target.key === stepKey(pass, target.place)
      ? target.place
      : null;

  const setOpen = (which: number, open: boolean) => {
    if (open) load(which);
    logDebug(["frontend"], open ? "a pass was opened" : "a pass was folded", {
      runId: run.id,
      phaseId: "working",
      pass: which,
    });
    setOpenPasses((held) => {
      const next = new Set(held);
      if (open) next.add(which);
      else next.delete(which);
      return next;
    });
  };
  /** Opens a pass. One that is open already is read again if its read failed. */
  const unfold = (which: number) => {
    if (openPasses.has(which)) load(which);
    else setOpen(which, true);
  };
  const openPass = (which: number) => {
    if (which === pass && asking !== null) {
      bring(QUESTION_KEY);
      return;
    }
    if (which === pass) {
      bring(entryKey(which, current?.review === "waiting" ? "work" : "review"));
      return;
    }
    unfold(which);
    bring(entryKey(which));
  };

  const findings = useMemo(() => runFindings(run), [run]);
  const speaking = speakingSteps(run, current, work);
  const reveal = (finding: RunFinding) => {
    const place = work ? placeAddressing(work.steps, finding.id) : null;
    if (place && pass !== null) {
      bring(stepKey(pass, place), place);
      return;
    }
    if (finding.pass !== pass) unfold(finding.pass);
    bring(entryKey(finding.pass, "review"));
  };

  const counts = useMemo(() => {
    const known = new Map<number, StepCounts>();
    for (const [which, read] of past) if (read) known.set(which, countSteps(read.steps));
    if (pass !== null && work) known.set(pass, countSteps(work.steps));
    return known;
  }, [past, pass, work]);
  const open = run.state === "reviewing" ? openFindings(run) : [];
  const recheck =
    run.state === "reviewing" && !reportsNoSteps(run)
      ? {
          checked: open.filter((held) => recheckState(review?.steps ?? null, held.id) === "checked")
            .length,
          total: open.length,
        }
      : null;
  const conflicts = runConflicts(
    run,
    pass ?? 1,
    conflictSteps(run, work?.steps ?? null),
    current?.verdict === "ready" || run.state === "completed",
  );

  const raisedAt = run.escalation?.raisedAt ?? "";
  const raised = Date.parse(raisedAt);
  // RTL-FR-WUSB: the anchor is known once the steps are read. A card that the
  // author has entered does not go there: it would lose the focus.
  const [entered, setEntered] = useState<{ raisedAt: string; place: StepPlace | null } | null>(null);
  const turnSteps = asking === "review" ? review : work;
  const place =
    entered?.raisedAt === raisedAt
      ? entered.place
      : turnSteps
        ? activePlace(turnSteps.steps)
        : null;
  const enter = () => {
    if (entered?.raisedAt !== raisedAt) setEntered({ raisedAt, place });
  };
  const asked =
    asking === null
      ? null
      : {
          phase: asking,
          place,
          atMs: Number.isNaN(raised) ? null : raised,
          card: (
            <div
              className="run-tl__question"
              data-reveal={QUESTION_KEY}
              data-testid="run-timeline-question"
              onFocusCapture={enter}
              onPointerDownCapture={enter}
            >
              {question}
            </div>
          ),
        };

  return (
    <div className="run-timeline" ref={rootRef}>
      <PassStrip
        run={run}
        views={views}
        counts={counts}
        recheck={recheck}
        nowMs={nowMs}
        onOpenPass={openPass}
        mergeStep={mergeStep}
      />
      {between}
      <div className="run-timeline__columns">
        <Timeline
          run={run}
          views={views}
          nowMs={nowMs}
          work={work}
          revision={revision}
          review={review}
          past={past}
          openPasses={openPasses}
          onTogglePass={(which) => {
            const closes = openPasses.has(which);
            setOpen(which, !closes);
            // RTL-FR-NVFD: a long pass that closes can leave its header above
            // the visible part.
            bring(entryKey(which), null, closes);
          }}
          reveal={revealed}
          onActivateStage={onActivateStage}
          // GRU-FR-SOIJ: one progress line at most, of the selected run.
          // RTL-FR-BEPU: an agent that waits for an answer does nothing now.
          nowLine={asking === null ? <ProgressText text={progress} /> : null}
          question={asked}
          workDetail={workDetail}
          reviewProfile={reviewProfile}
          proof={proof}
          end={end}
        />
        <div className="run-timeline__side">
          <ConflictsLedger run={run} conflicts={conflicts} />
          <FindingsLedger findings={findings} speaking={speaking} onReveal={reveal} />
          {side}
          {asking !== null && (
            <OpenQuestion run={run} onReveal={() => bring(QUESTION_KEY)} />
          )}
          {escalations}
        </div>
      </div>
    </div>
  );
}
