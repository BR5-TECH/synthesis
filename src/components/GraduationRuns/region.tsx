/**
 * The body of the selected run's region
 * (`../../../specifications/ui/GRU-graduation-runs.md`).
 *
 * Everything the region says about one run, task run or pull run: its title
 * and state, where it runs, its condition in one line, what blocks or stopped
 * it, its run timeline (`../../../specifications/ui/RTL-run-timeline.md`) with
 * the escalation it waits on, how it ended, and the foot bar of actions.
 * A pull run renders on the same terms as every
 * run, with its own title, provenance, strategy, unresolved paths and
 * result added (GRU-FR-CXLB). A PR summary run has a stage row and no timeline
 * (GRU-FR-IZKI). An apply run and a rework run render with the
 * words of their phase, their change, and, for an apply run, the task counts
 * and the check state (GRU-FR-SOFY, GRU-FR-PXCW, GRU-FR-HZLV).
 */

import { useMemo, type MutableRefObject, type ReactNode } from "react";

import { useCountdownClock } from "../../hooks/useCountdownClock";
import { logInfo } from "../../logging";
import { formatSectionAddress } from "../../settingsWindow";
import {
  STAGE_TIME_LIMIT_ITEM,
  TOTAL_TIME_LIMIT_ITEM,
} from "../../state/graduationLoopSettings";

import {
  aheadOf,
  blockerStatement,
  blockerDetail,
  blockerFrame,
  openSpecBlockerFailure,
  pushRefusalStatement,
  commitSummary,
  conditionOf,
  conditionSentence,
  failureStatement,
  FAILED_HOLD_STATEMENT,
  runConflicts,
  runsRemovedByDiscard,
  hasReadableProgress,
  isTasklessRun,
  iterationLabel,
  retryStatement,
  outcomeStatement,
  provenanceLine,
  EXECUTOR_WAIT_SENTENCE,
  slotWaitSentence,
  waitsForExecutor,
  waitsForSlot,
  targetHoldStatement,
  restartedAsStatement,
  restartedFromStatement,
  runTitle,
  stageHistory,
  stageOf,
  stageDescriptorsFor,
  stateLabelOf,
  totalTimeLimitDetail,
  totalTimeLimitHeadline,
  totalTimeLimitRestOf,
  checksNotPassedRestOf,
  planRestOf,
  changeRunPhase,
  checkStateOf,
  tasksSentence,
  holdsOpenToolEscalation,
  liveUntilOf,
} from "../../state/graduation";
import { useApplyProgress } from "../../state/openspec/applyProgress";
import { stagesWithLogAccess } from "../../state/graduation/logScopes";
import type {
  GraduationCapacity,
  GraduationQueue,
  GraduationRun,
  OpenSpecFailure,
} from "../../types";
import { RunProgress } from "../RunProgress";
import { ExecutorLine } from "./executorLine";
import { RemoteIndicator } from "./remoteIndicator";
import { OpenSpecFailureNotice } from "../OpenSpecFailureNotice";
import { RunActionRow, type PressedAction, type RunAct } from "./actionRow";
import type { RunPlaceHandlers } from "./placeActions";
import { ChecksNotPassedRest } from "./checksRest";
import { PlanRestNotice } from "./planRest";
import { RunEscalationForm } from "./escalation";
import { EscalationsLog } from "./escalationsLog";
import { MergePublication, MergeRestartLine, MergeResult } from "./merge";
import { RunPathLists } from "./changeSet";
import { ConflictsLedger } from "./conflictsLedger";
import type { MergeStep } from "./passStrip";
import { ProgressLine } from "./progressLine";
import { PrSummaryResult } from "./prSummary";
import { AssistanceLine } from "./assistance";
import { RunPullRequestLines, useRunPullRequest } from "./pullRequest";
import { ProofLine } from "./proofLine";
import { RunNotes } from "./runNotes";
import { RunSteering } from "./runSteering";
import { RunTimeline } from "./runTimeline";
import { isWorkDone } from "../../types/graduation";

/**
 * GRU-FR-BRJS: the states whose own paragraph already says what the run is
 * doing, so the condition line does not say it twice.
 */
const SAYS_ITSELF = ["blocked", "interrupted", "failed", "discarded"];

/**
 * GRU-FR-BRJS / GRU-FR-WKTL / GRU-FR-WVDV / GRU-FR-TCSM: whether the run's
 * own paragraph says what it is doing. A run at rest on the total time limit,
 * on checks that did not pass, or on a plan rest has one too.
 */
function saysItself(run: GraduationRun): boolean {
  return (
    SAYS_ITSELF.includes(run.state) ||
    totalTimeLimitRestOf(run) !== null ||
    checksNotPassedRestOf(run) !== null ||
    planRestOf(run) !== null
  );
}

export interface RunRegionProps {
  run: GraduationRun;
  /** Every run the project holds, for what a run says about its restarts. */
  runs: GraduationRun[];
  queue: GraduationQueue | null;
  capacity: GraduationCapacity | null;
  busy: boolean;
  act: RunAct;
  onOpenTask?: (taskId: string) => void;
  /** GRU-FR-FITU: absent where the surface offers no follow-up and no terminal. */
  places?: RunPlaceHandlers;
  /** GRU-FR-QLRQ: opens a project settings section. */
  onOpenSettings?: (address: string) => void;
  /** GLW-FR-ALZI: the author activated a stage that holds a log. */
  onActivateStage: (stageId: string, pass?: number | null) => void;
  /** GEA-FR-VIPR: the backend accepted an answer set. */
  onAnswered: () => void;
  /** GRT-FR-XHLN: the run an accepted restart created. */
  onRestarted: (created: GraduationRun) => void;
  /** GRU-FR-KQPE: the refusal of this run's last row act. */
  refusal: string | null;
  /** GRU-FR-BPNJ: the OpenSpec failure of that refusal, for its notice. */
  refusalFailure?: OpenSpecFailure | null;
  pressedRef: MutableRefObject<PressedAction | null>;
  openRestart: boolean;
  onRestartOpened: () => void;
  /** FRT-FR-HBBT / FRT-FR-ZYLZ: what a host adds under the answering surface. */
  escalationAside?: ReactNode;
  /** RTL-FR-FDNN / FRT-FR-KFTA: the Merge box a host puts at the end of the strip. */
  mergeStep?: MergeStep;
  /** RTL-FR-MHOG: the review profile of the run, where a host names one. */
  reviewProfile?: string | null;
}

/**
 * GRU-FR-BRJS: the condition of the run in one line, and the outcome of a run
 * that ended. Null where a paragraph of the region says it.
 */
function conditionLine(
  run: GraduationRun,
  queue: GraduationQueue | null,
  capacity: GraduationCapacity | null,
  nowMs: number,
): string | null {
  // GRU-FR-QYEE: the failure of a failed run is a paragraph of its own.
  if (run.state === "failed") return null;
  const outcome = outcomeStatement(run);
  if (outcome) return outcome;
  // GRU-FR-KMNF: a run that waits for a project slot has a sentence of its own.
  if (saysItself(run) || waitsForSlot(run, capacity) || waitsForExecutor(run, capacity)) return null;
  return conditionSentence(
    run,
    queue ? aheadOf(queue, run.id) : null,
    waitsForSlot(run, capacity),
    nowMs,
  );
}

/**
 * GRU-FR-XKCB / GRU-FR-TWVA: whether the answering surface renders. A run
 * that rests on its escalation offers it, and so does a turn that holds an
 * open tool-form escalation. A record that still names questions while some
 * other turn runs offers no answer to them.
 */
function offersAnswer(run: GraduationRun): boolean {
  if (!run.escalation) return false;
  return run.state === "awaiting_author" || holdsOpenToolEscalation(run);
}

export function RunRegion({
  run,
  runs,
  queue,
  capacity,
  busy,
  act,
  onOpenTask,
  places,
  onOpenSettings,
  onActivateStage,
  onAnswered,
  onRestarted,
  refusal,
  refusalFailure = null,
  pressedRef,
  openRestart,
  onRestartOpened,
  escalationAside,
  mergeStep,
  reviewProfile,
}: RunRegionProps) {
  const title = runTitle(run);
  // GRU-FR-IMYZ: the target branch, pull request and note, read for a stream run.
  const pullRequest = useRunPullRequest(run);
  const phase = changeRunPhase(run);
  // GRU-FR-PXCW: read when the run is selected and on each change of it. A
  // read that fails shows the short form of its notice.
  const { progress, failure: progressFailure } = useApplyProgress({
    streamId: run.streamId,
    change: run.openspec?.change ?? "",
    runId: run.id,
    enabled: phase === "apply" && Boolean(run.streamId),
    keepOnFailure: false,
    surface: "graduation_run_tasks",
  });
  const checkState = checkStateOf(run);
  // GRU-FR-APOD: the state sentence counts the whole minutes left of a live
  // wait, so the region renders again each minute while one runs.
  const nowMs = useCountdownClock([liveUntilOf(run)]);
  // GRU-FR-LBPR: an OpenSpec blocker is stated in its failure notice. A
  // reload gives a new run object with the same blocker, so the failure is
  // read once for each blocker, by its content, and its notice appears once
  // (OFN-FR-LKAT).
  const blockerKey = `${run.state}|${JSON.stringify(run.blocker ?? null)}`;
  const openspecBlocker = useMemo(
    () => openSpecBlockerFailure(run),
    // The key holds everything the failure is read from.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [blockerKey, run.openspec?.change],
  );
  // GRU-FR-CKOB, GRU-FR-IZKI: a record this build does not recognise has no
  // timeline, and a PR summary run or a drift run (GRU-FR-YREV) has a stage row.
  const taskless = isTasklessRun(run);
  const timeline = !taskless && hasReadableProgress(run.observability);
  const condition = conditionLine(run, queue, capacity, nowMs);
  const steering = (
    // GRU-FR-UEYS: keyed by run and by name. A sibling keyed by the run id alone
    // would share the key, and React then keeps one run's part in another's.
    <RunSteering key={`steering:${run.id}`} run={run} onAnswered={onAnswered} />
  );
  // GRU-FR-DRXO / GRU-FR-UZRE / GRU-FR-GEAT / GRU-FR-IHCV.
  const proof = <ProofLine run={run} onChanged={onAnswered} />;
  // GRU-FR-FZCN: an escalation, and the answers it is waiting for. The questions
  // and the fields are one surface: questions the author cannot answer are a run
  // nothing can release. GRU-FR-XKCB: only while the run waits on the author, so
  // a record that still names questions while a turn runs offers no answer.
  // GRU-FR-TWVA: a turn that holds an open tool-form escalation offers it too,
  // and keeps every control of its state.
  const escalation = offersAnswer(run) && (
    <>
      <RunEscalationForm run={run} busy={busy} onAnswered={onAnswered} nowMs={nowMs} />
      {escalationAside}
    </>
  );
  // GRU-FR-LKDU / GRU-FR-HFOJ: the agent notes and the follow-ups stand above
  // the Escalations log. Keyed by run, so no refusal or open description goes
  // from one run to the next.
  const notes = (
    <RunNotes
      key={`notes:${run.id}`}
      run={run}
      onChanged={onAnswered}
      onOpenTask={onOpenTask}
    />
  );
  // GRU-FR-NQLG: keyed by run, so another run starts collapsed.
  const decisions = <EscalationsLog key={`escalations:${run.id}`} run={run} />;
  const end = (
    <>
      {isWorkDone(run) && commitSummary(run) && (
        <p className="graduation__outcome" data-testid="graduation-commits">
          {commitSummary(run)}
        </p>
      )}
      {/* GRU-FR-JRMA: what a pull run landed. */}
      <MergeResult run={run} />
    </>
  );
  return (
    <>
      <div className="graduation__head">
        {/* GRU-FR-HDPQ: a pull run's title stands where a task run's task
            name does. */}
        <span className="graduation__name">{title}</span>
        {/* GRU-FR-YHFQ: a propose run names the change it writes, beside its
            source task, in every state. An apply run and a rework run name
            their change in the place of a source task (GRU-FR-HABG). */}
        {run.openspec && (
          <span className="graduation__change t-meta" data-testid="graduation-openspec-change">
            Change {run.openspec.change}
          </span>
        )}
        <span className="spacer" />
        {/* GRU-FR-NBRO: the state in words and in accessible semantics rather
            than by colour, and announced when it changes. */}
        <span
          className="badge"
          role="status"
          aria-live="polite"
          data-testid="graduation-state"
        >
          {stateLabelOf(run)}
        </span>
      </div>
      {/* GRU-FR-UKNC: what this run is writing against. */}
      <p className="t-meta graduation__provenance" data-testid="graduation-provenance">
        {provenanceLine(run, Boolean(run.streamId))}
      </p>
      {/* GRU-FR-YHFQ: a rework run renders the author's instruction as
          escaped plain text. */}
      {phase === "rework" && run.openspec?.instruction && (
        <p className="graduation__instruction" data-testid="graduation-rework-instruction">
          <span className="t-eyebrow">Instruction</span>
          <span className="graduation__instruction-text">{run.openspec.instruction}</span>
        </p>
      )}
      {/* RXU-FR-INDI: where the turns of the run execute, when not here. */}
      <RemoteIndicator run={run} />
      {/* GRU-FR-EXNM, GRU-FR-WAIX, GRU-FR-MVEX. */}
      <ExecutorLine key={`executor:${run.id}`} run={run} onMoved={onAnswered} />
      {/* GRU-FR-KWNI / GRU-FR-DLMZ / GRU-FR-RSNM / GRU-FR-UFPW: the target
          branch, and the pull request or why none was made. */}
      <RunPullRequestLines run={pullRequest.shown} unreadable={pullRequest.unreadable} />
      <AssistanceLine run={pullRequest.shown} />
      {/* GRU-FR-PRNW: the strategy a pull run holds. */}
      <MergePublication run={run} />
      <MergeRestartLine run={run} />
      {/* GRU-FR-PFBY: a queued direct run whose pinned branch is not checked
          out says which branch it waits for. */}
      {targetHoldStatement(run) && (
        <p
          className="graduation__warning"
          role="status"
          data-testid="graduation-target-hold"
        >
          {targetHoldStatement(run)}
        </p>
      )}

      {/* GRU-FR-KMNF: a queued run that waits for a project slot says so, with
          the limit and the slots held. A run that waits behind a run of its own
          queue keeps the sentence for that queue instead. */}
      {capacity && waitsForSlot(run, capacity) && (
        <p className="t-meta" role="status" data-testid="graduation-run-slot-wait">
          {slotWaitSentence(capacity)}
        </p>
      )}
      {/* GRU-FR-WEXC. */}
      {waitsForExecutor(run, capacity) && (
        <p className="t-meta" role="status" data-testid="graduation-run-executor-wait">
          {EXECUTOR_WAIT_SENTENCE}
        </p>
      )}

      {/* GRU-FR-IZKI, GRU-FR-AQKZ, GRU-FR-YREV: the three stages of a PR summary run or a drift run. */}
      {taskless && hasReadableProgress(run.observability) && (
        <div className="graduation__stage-row">
          <RunProgress
            // GRU-FR-ZBMU / GRU-FR-TQJW: each stage carries whether the run's
            // log indexes hold a segment for it.
            stages={stagesWithLogAccess(stageDescriptorsFor(run), run.logs)}
            onActivateStage={onActivateStage}
            currentStage={stageOf(run) ?? "queued"}
            condition={conditionOf(run)}
            conditionSentence={conditionSentence(
              run,
              queue ? aheadOf(queue, run.id) : null,
              waitsForSlot(run, capacity),
              nowMs,
            )}
            iterationLabel={iterationLabel(run)}
            history={stageHistory(run)}
            showLoops={false}
            outcome={outcomeStatement(run)}
            label={`Progress of ${title}`}
          />
        </div>
      )}
      {/* GRU-FR-NPQY: the progress line of a PR summary run. */}
      {taskless && <ProgressLine key={`progress:${run.id}`} run={run} />}
      {/* GRU-FR-BRJS: what the run does or waits for, or how it ended. The stage
          row of a PR summary run says it. */}
      {condition && !(taskless && hasReadableProgress(run.observability)) && (
        <p
          className="graduation__provenance"
          role="status"
          aria-live="polite"
          data-testid="graduation-condition"
        >
          {condition}
        </p>
      )}
      {/* GRU-FR-LBPR: an author repeating a Continue can otherwise see nothing
          that says they are repeating it. */}
      {retryStatement(run) && (
        <p className="t-meta" data-testid="graduation-retries">
          {retryStatement(run)}
        </p>
      )}

      {/* GRU-FR-LBPR / GRU-FR-FZCN / GRU-FR-DBUS: a run resting on a blocker
          states it in either state that carries one. */}
      {blockerStatement(run) && (
        <p
          className="graduation__blocker graduation__warning"
          data-testid="graduation-blocker"
        >
          {blockerStatement(run)}
          {blockerDetail(run) && (
            <span
              className="graduation__blocker-detail t-meta"
              data-testid="graduation-blocker-detail"
            >
              {blockerDetail(run)}
            </span>
          )}
        </p>
      )}

      {/* GRU-FR-LBPR / OFN-FR-DPIJ: an OpenSpec blocker in its notice. The
          Continue of the action row is its retry, so the notice offers none.
          Open OpenSpec change opens the change of the run on its stream. */}
      {openspecBlocker && (
        <div
          className="graduation__blocker graduation__warning"
          data-testid="graduation-blocker"
        >
          <OpenSpecFailureNotice
            failure={openspecBlocker}
            surface="graduation_run_blocker"
            change={run.openspec?.change ?? null}
            location={run.streamId ? { kind: "stream", streamId: run.streamId } : null}
            streamName={run.streamName || undefined}
            frame={blockerFrame(run)}
          />
        </div>
      )}

      {/* GRU-FR-BHJO: a headline that names why it stopped, and then what the
          backend said about it. GRU-FR-QLRQ: a run stopped at its time limit
          routes to the setting that sets the limit, so the author can raise it
          before Continue. */}
      {run.state === "interrupted" && (
        <p className="graduation__warning" data-testid="graduation-interruption">
          {conditionSentence(run)}
          {run.interruption?.detail ? (
            <span className="t-meta"> {run.interruption.detail}</span>
          ) : null}
          {run.interruption?.reason === "execution_timeout" && onOpenSettings ? (
            <>
              {" "}
              <button
                type="button"
                className="btn btn--sm btn--ghost graduation__warning-action"
                data-testid="graduation-change-time-limit"
                onClick={() => {
                  logInfo(["frontend"], "graduation run routed to the time limit setting", {
                    runId: run.id,
                    setting: STAGE_TIME_LIMIT_ITEM,
                  });
                  onOpenSettings(
                    formatSectionAddress("project", "graduation", STAGE_TIME_LIMIT_ITEM),
                  );
                }}
              >
                Change the time limit
              </button>
            </>
          ) : null}
        </p>
      )}

      {/* GRU-FR-WKTL / GRU-FR-TTLR: a run at rest on its total time limit says
          the limit and the time it used, and routes to the setting that sets
          the limit, so the author can raise it before Continue. It spent no
          pass budget, so it says none. */}
      <TotalTimeLimitRest run={run} onOpenSettings={onOpenSettings} />

      {/* GRU-FR-WVDV: a run whose required checks did not pass says why, names
          each check that did not pass, and says that nothing went to review
          and nothing was committed. */}
      <ChecksNotPassedRest run={run} />

      {/* GRU-FR-TCSM / GRU-FR-TVDF / GRU-FR-PZJY: an apply run at rest on a
          plan rest says what it asks, and where the author answers it. It
          holds no escalation, so no question form renders (GRU-FR-FZCN). */}
      <PlanRestNotice run={run} />

      {/* GRU-FR-TFEZ: a push the remote did not take, said once. */}
      {pushRefusalStatement(run) && (
        <p className="graduation__warning" data-testid="graduation-push-refused">
          {pushRefusalStatement(run)}
        </p>
      )}

      {/* GRU-FR-QYEE / GRU-FR-QMWX: a failed run states the typed failure. It
          is read from the run rather than from the stage row, so a record this
          build cannot render never takes it away. */}
      {run.state === "failed" && (
        <p className="graduation__warning" data-testid="graduation-failure">
          {failureStatement(run)}
        </p>
      )}
      {/* GRU-FR-QYEE: a failed run holds its queue until the author discards
          it, so the runs behind it say they wait and what the discard does. */}
      {run.state === "failed" && runsRemovedByDiscard(queue, run).length > 0 && (
        <p className="t-meta" data-testid="graduation-failed-hold">
          {FAILED_HOLD_STATEMENT}
        </p>
      )}

      {timeline ? (
        <RunTimeline
          // RTL-FR-DMRK: another run starts with nothing of this one.
          key={`timeline:${run.id}`}
          run={run}
          onActivateStage={onActivateStage}
          mergeStep={mergeStep}
          reviewProfile={reviewProfile}
          between={steering}
          question={escalation}
          side={
            <>
              <RunPathLists run={run} />
              {notes}
            </>
          }
          escalations={decisions}
          // GRU-FR-PXCW / GRU-FR-HZLV: the tasks and the checks of an apply run.
          workDetail={
            phase === "apply" ? (
              <ApplyWork
                tasks={run.state === "working" && progress ? tasksSentence(progress) : null}
                failure={run.state === "working" ? progressFailure : null}
                checks={checkState}
              />
            ) : undefined
          }
          proof={proof}
          end={end}
        />
      ) : (
        <>
          {steering}
          {proof}
          {escalation}
          {/* RTL-FR-JGVW: the conflicts are the merge's own, and no part of the
              record that this build cannot read. */}
          <ConflictsLedger
            run={run}
            conflicts={runConflicts(run, null, { steps: null, live: false }, false)}
          />
          {/* GRU-FR-AQKZ: a PR summary run shows no change set. */}
          {!taskless && <RunPathLists run={run} />}
          {notes}
          {decisions}
          {end}
        </>
      )}

      {/* GRU-FR-DQSA: what a completed PR summary run wrote. */}
      <PrSummaryResult run={run} />

      {restartedFromStatement(run) && (
        <p className="t-meta" data-testid="graduation-restarted-from">
          {restartedFromStatement(run)}
        </p>
      )}
      {restartedAsStatement(run, runs) && (
        <p className="t-meta" data-testid="graduation-restarted-as">
          {restartedAsStatement(run, runs)}
        </p>
      )}

      {/* GRU-FR-OZAR: the action row is a foot bar pinned to the bottom edge of
          the region, and the refusal it issues stands in it (GRU-FR-KQPE), so
          neither needs a scroll to reach. */}
      <div className="graduation__foot">
        <RunActionRow
          run={pullRequest.shown}
          onPullRequestStatus={pullRequest.apply}
          queue={queue}
          busy={busy}
          act={act}
          onOpenTask={onOpenTask}
          places={places}
          onRestarted={onRestarted}
          refusal={refusal}
          refusalFailure={refusalFailure}
          pressedRef={pressedRef}
          openRestart={openRestart}
          onRestartOpened={onRestartOpened}
        />
      </div>
    </>
  );
}

/** GRU-FR-PXCW, GRU-FR-HZLV: the task sentence and the check state of an apply run. */
function ApplyWork({
  tasks,
  failure,
  checks,
}: {
  tasks: string | null;
  failure: string | null;
  checks: string | null;
}) {
  if (!tasks && !failure && !checks) return null;
  return (
    <div className="run-tl__note">
      {tasks && <p data-testid="graduation-tasks">{tasks}</p>}
      {failure && <p data-testid="graduation-tasks-failure">{failure}</p>}
      {checks && <p data-testid="graduation-check-state">{checks}</p>}
    </div>
  );
}

/** GRU-FR-WKTL / GRU-FR-TTLR: the paragraph of a run at rest on its total time limit. */
function TotalTimeLimitRest({
  run,
  onOpenSettings,
}: {
  run: GraduationRun;
  onOpenSettings?: (address: string) => void;
}) {
  const rest = totalTimeLimitRestOf(run);
  if (!rest) return null;
  return (
    <p className="graduation__warning" data-testid="graduation-rest">
      {totalTimeLimitHeadline(rest)}
      <span className="t-meta" data-testid="graduation-rest-detail">
        {" "}
        {totalTimeLimitDetail(rest)}
      </span>
      {onOpenSettings ? (
        <>
          {" "}
          <button
            type="button"
            className="btn btn--sm btn--ghost graduation__warning-action"
            data-testid="graduation-change-total-time-limit"
            onClick={() => {
              logInfo(["frontend"], "graduation run routed to the time limit setting", {
                runId: run.id,
                setting: TOTAL_TIME_LIMIT_ITEM,
              });
              onOpenSettings(
                formatSectionAddress("project", "graduation", TOTAL_TIME_LIMIT_ITEM),
              );
            }}
          >
            Change the time limit
          </button>
        </>
      ) : null}
    </p>
  );
}
