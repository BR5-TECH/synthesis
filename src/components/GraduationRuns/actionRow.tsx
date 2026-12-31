/**
 * The selected run's action row
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-XQVG,
 * GRU-FR-DVWY, GRU-FR-WDWB, GRU-FR-KQPE, GRU-FR-ZMHB, GRU-FR-PVXD,
 * GRU-FR-CLFA, GRU-FR-WPZN).
 *
 * The row also holds **Follow-up task** and **Open terminal** of a run at rest
 * (GRU-FR-FITU).
 *
 * The row's controls, the refusal of an act one of them issued, and where
 * keyboard focus goes when that act settles stand here together, beside the
 * controls the rules are about.
 */

import { useEffect, useRef, useState, type MutableRefObject } from "react";

import * as api from "../../api";
import {
  actionsFor,
  canRestart,
  changeRunPhase,
  continueRefusalMessage,
  discardStatement,
  graduationErrorMessage,
  isChangeRun,
  isResume,
  isTerminalRun,
  offersPlaceActions,
  planThreadOf,
  removalStatement,
  runsRemovedByDiscard,
  runTitle,
} from "../../state/graduation";
import { refusalWords } from "../Factory/tabs/btdModel";
import { isPullRequestNote, pushOnlyLine } from "../../state/graduation/pullRequest";
import type { RunAction } from "../../state/graduation/runState";
import {
  isWorkDone,
  type GraduationQueue,
  type GraduationRun,
  type OpenSpecFailure,
  type RunPullRequestStatus,
} from "../../types";
import { OpenSpecFailureNotice } from "../OpenSpecFailureNotice";
import { RunPlaceActions, type RunPlaceHandlers } from "./placeActions";
import { SendBackForm } from "../Factory/tabs/SendBackForm";
import { RestartRegionControl } from "./restart";
import { showDrift } from "../../state/driftRoutes";
import { openOpenSpecChange } from "../../state/openspec/changeRoutes";

/** The action-row control an act was issued from, and the run it acted on. */
export interface PressedAction {
  runId: string;
  action: RunAction;
}

/**
 * One act on a run. `pressed` names the row control that issued it,
 * `onRefused` hands a refusal to a control that renders it itself, and `words`
 * turns a refusal into the words the author reads, where the default words of
 * `graduationErrorMessage` are not the right ones. The answer says whether the
 * act was accepted.
 */
export type RunAct = (
  what: string,
  action: () => Promise<unknown>,
  pressed?: PressedAction,
  onRefused?: (message: string) => void,
  words?: (raw: string) => string,
) => Promise<boolean>;

/** GRU-FR-PVXD: the control that takes another's place in the row. */
const COUNTERPART: Partial<Record<RunAction, RunAction>> = {
  pause: "continue",
  continue: "pause",
  "stop-assistance": "resume-assistance",
  "resume-assistance": "stop-assistance",
};

export interface RunActionRowProps {
  run: GraduationRun;
  /** GRU-FR-CLFA: the runs the project holds, for the runs a discard removes. */
  queue?: GraduationQueue | null;
  busy: boolean;
  act: RunAct;
  onOpenTask?: (taskId: string) => void;
  /** GRT-FR-XHLN: the run an accepted restart created. */
  onRestarted: (created: GraduationRun) => void;
  /** The refusal of this run's last row act, where it was refused. */
  refusal: string | null;
  /**
   * GRU-FR-BPNJ: the OpenSpec failure of that refusal, which renders its
   * failure notice in place of the words.
   */
  refusalFailure?: OpenSpecFailure | null;
  /** The row control the act in flight was issued from. */
  pressedRef: MutableRefObject<PressedAction | null>;
  /** GRT-FR-AMHS: the rail's Restart asks this run's confirmation to open. */
  openRestart: boolean;
  onRestartOpened: () => void;
  /** GRU-FR-QHZO / GRU-FR-DSAJ: the answer of a create or a refresh of the pull request. */
  onPullRequestStatus?: (status: RunPullRequestStatus) => void;
  /** GRU-FR-FITU: absent where the surface offers no follow-up and no terminal. */
  places?: RunPlaceHandlers;
}

export function RunActionRow({
  run,
  queue = null,
  busy,
  act,
  onOpenTask,
  onRestarted,
  refusal,
  refusalFailure = null,
  pressedRef,
  openRestart,
  onRestartOpened,
  onPullRequestStatus,
  places,
}: RunActionRowProps) {
  const rowRef = useRef<HTMLDivElement>(null);
  const refusalRef = useRef<HTMLDivElement & HTMLParagraphElement>(null);
  // GRU-FR-CLFA: the act that waits for the author's confirmation.
  const [confirming, setConfirming] = useState<"discard" | "revert" | null>(null);
  // GRU-FR-WPZN: the question of Send back is open.
  const [sendingBack, setSendingBack] = useState(false);
  const [cancelledSendBack, setCancelledSendBack] = useState(0);
  useEffect(() => {
    if (cancelledSendBack === 0) return;
    rowRef.current?.querySelector<HTMLElement>('[data-action="send-back"]')?.focus();
  }, [cancelledSendBack]);
  // GRU-FR-NHQE: the focus goes to the answer that changes nothing.
  const cancelRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (confirming) cancelRef.current?.focus();
  }, [confirming]);
  const confirmingRef = useRef(confirming);
  confirmingRef.current = confirming;
  const cancelConfirm = () => {
    const action = confirmingRef.current;
    setConfirming(null);
    rowRef.current?.querySelector<HTMLElement>(`[data-action="${action}"]`)?.focus();
  };
  const removed = runsRemovedByDiscard(queue, run);
  // A revert of a run that has ended ends nothing, so it removes nothing.
  const removedByRevert = isTerminalRun(run.state) ? [] : removed;
  useEffect(() => {
    setConfirming(null);
  }, [run.id, run.state]);
  // A run goes to `waiting` by itself, and the text of the author must stay.
  useEffect(() => setSendingBack(false), [run.id]);

  // GRU-FR-ZMHB / GRU-FR-PVXD: the row's controls were disabled while the act
  // ran, which drops focus to the page body. Once it settles, focus comes back
  // to this run's row — but only where it was lost, never from where the author
  // moved it, and never into a run selected meanwhile.
  useEffect(() => {
    if (busy) return;
    const pressed = pressedRef.current;
    // A press for another run is left for the row of that run: an accepted
    // restart names the run it created before that run's row stands
    // (GRT-FR-XHLN). The section drops a press no selected run owns.
    if (!pressed || pressed.runId !== run.id) return;
    pressedRef.current = null;
    const row = rowRef.current;
    if (!row) return;
    const active = document.activeElement;
    if (active && active !== document.body && !row.contains(active)) return;
    const offered = (action: RunAction | undefined) =>
      action
        ? row.querySelector<HTMLElement>(`[data-action="${action}"]:not(:disabled)`)
        : null;
    const target =
      offered(pressed.action) ??
      offered(COUNTERPART[pressed.action]) ??
      // GRU-FR-SHQM: a control held with `aria-disabled` comes after.
      row.querySelector<HTMLElement>('button:not(:disabled):not([aria-disabled="true"])');
    target?.focus();
  }, [busy, run.id, pressedRef]);

  // GRU-FR-KQPE: a refusal the author cannot see is no refusal, so the run
  // region brings it into view beside the row that issued it.
  useEffect(() => {
    if (refusal) refusalRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [refusal]);

  const from = (action: RunAction): PressedAction => ({ runId: run.id, action });
  const actions = actionsFor(run);
  // The first control that ends the run or starts it again.
  const found = actions.findIndex((a) => a === "revert" || a === "restart" || a === "discard");
  const endings = found < 0 ? actions.length : found;

  const asksWhatIsWrong = sendingBack && actions.includes("send-back");

  const control = (action: RunAction) => {
    switch (action) {
      case "open-task":
        // GRU-FR-ZMHB: it only navigates, so it stays enabled.
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            onClick={() => onOpenTask?.(run.input.draftId)}
          >
            Open task
          </button>
        );
      case "pause":
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() =>
              act("Paused the run.", () => api.pauseGraduationRun(run.id), from(action))
            }
          >
            Pause
          </button>
        );
      case "continue":
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--primary"
            data-action={action}
            disabled={busy}
            onClick={() =>
              act(
                "Continued the run.",
                () => api.continueGraduationRun(run.id),
                from(action),
                undefined,
                // GRU-FR-BPNJ: a plan rest states its own refusals.
                (raw) => continueRefusalMessage(run, raw),
              )
            }
          >
            {isResume(run) ? "Resume" : "Continue"}
          </button>
        );
      case "create-pr":
        // GRU-FR-QHZO: the pull request end runs again, and a refusal
        // renders beside this row (GRU-FR-KQPE). An end that made no pull
        // request answers with its note, which is a refusal too.
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() =>
              act(
                "Created the pull request.",
                async () => {
                  const status = await api.createRunPullRequest(run.id);
                  onPullRequestStatus?.(status);
                  if (!status.pullRequest && status.prNote) throw status.prNote;
                },
                from(action),
                undefined,
                (raw) => (isPullRequestNote(raw) ? pushOnlyLine(raw) : graduationErrorMessage(raw)),
              )
            }
          >
            Create pull request
          </button>
        );
      case "refresh-pr":
        // GRU-FR-DSAJ: one read of the state now.
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() =>
              act(
                "Read the state of the pull request.",
                () => api.refreshRunPullRequest(run.id).then(onPullRequestStatus),
                from(action),
              )
            }
          >
            Refresh pull request
          </button>
        );
      case "send-back":
        // GRU-FR-WPZN: the text comes first, and then a new run corrects the work.
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() => setSendingBack(true)}
          >
            Send back
          </button>
        );
      case "stop-assistance":
        // GRU-FR-KTBD: a current attempt ends with it.
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() =>
              act(
                "Stopped assistance for the run.",
                () => api.stopRunAssistance(run.id),
                from(action),
              )
            }
          >
            Stop assistance
          </button>
        );
      case "resume-assistance":
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() =>
              act(
                "Resumed assistance for the run.",
                () => api.resumeRunAssistance(run.id),
                from(action),
              )
            }
          >
            Resume assistance
          </button>
        );
      case "revert":
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--default"
            data-action={action}
            disabled={busy}
            onClick={() =>
              removedByRevert.length > 0
                ? setConfirming("revert")
                : act(
                    "Reverted the run's commits.",
                    () => api.revertGraduationRun(run.id),
                    from(action),
                  )
            }
          >
            Revert
          </button>
        );
      case "discard":
        return (
          <button
            key={action}
            type="button"
            className="btn btn--sm btn--danger"
            data-action={action}
            disabled={busy}
            onClick={() => setConfirming("discard")}
          >
            Discard run
          </button>
        );
      case "answer":
        // The form above is where an escalation is answered, so the
        // action row carries no second route to it.
        return null;
      case "restart":
        return canRestart(run) ? (
          <RestartRegionControl
            // Keyed by the run as well as by the act: a control
            // holding an open confirmation must not be handed to
            // the next run the author selects.
            key={`${action}-${run.id}`}
            run={run}
            busy={busy}
            act={act}
            onRestarted={onRestarted}
            openRequested={openRestart}
            onOpenRequestTaken={onRestartOpened}
          />
        ) : null;
      default:
        return null;
    }
  };

  return (
    <>
      {/* GRU-FR-WPZN: the question takes the place of the row, so its buttons
          stay in view in a low panel. */}
      {!asksWhatIsWrong && (
        <div className="graduation__actions" ref={rowRef}>
          {actions.slice(0, endings).map(control)}
          {/* GRU-FR-FITU: after the pull request controls. */}
          {places && offersPlaceActions(run) && (
            <RunPlaceActions key={run.id} run={run} places={places} />
          )}
          {actions.slice(endings).map(control)}
          {/* GRU-FR-YREV: it only navigates, so it stays enabled. */}
          {run.drift && (
            <button type="button" className="btn btn--sm btn--default" data-action="open-differences" onClick={() => showDrift(run.drift!.checkId)}>
              Open the differences
            </button>
          )}
          {/* GRU-FR-LTWN: a completed propose run opens the change it wrote, on
              its stream, and an apply run or a rework run opens its change in
              every state. It only navigates, so it stays enabled. GRU-FR-IKEQ:
              a rework run opens it with its request thread selected, and a run
              at rest on a plan rest with its plan thread (GRU-FR-TCSM). */}
          {run.openspec &&
            (isWorkDone(run) || isChangeRun(run)) &&
            run.streamId && (
            <button
              type="button"
              className="btn btn--sm btn--default"
              data-action="open-change"
              onClick={() =>
                openOpenSpecChange(
                  { kind: "stream", streamId: run.streamId },
                  run.openspec!.change,
                  {
                    streamName: run.streamName || undefined,
                    ...(changeRunPhase(run) === "rework"
                      ? { thread: run.openspec!.threadId ?? null }
                      : // GRU-FR-TCSM / GRU-FR-TVDF: a plan rest opens it with
                        // the plan thread selected (OCW-FR-QSZP).
                        planThreadOf(run)
                        ? { thread: planThreadOf(run) }
                        : {}),
                  },
                )
              }
            >
              Open OpenSpec change
            </button>
          )}
        </div>
      )}
      {asksWhatIsWrong && (
        <SendBackForm
          busy={busy}
          rows={2}
          line="The branch and its pull request stay. A new run corrects the work on the same branch with this text."
          onSend={async (instruction) => {
            let created: GraduationRun | null = null;
            const started = await act(
              "Sent the work back.",
              async () => {
                created = await api.sendBackGraduationRun(run.id, instruction);
              },
              from("send-back"),
              undefined,
              (raw) => {
                const words = graduationErrorMessage(raw);
                // GRU-FR-YRSQ: a run of the Factory is refused with the state of its item.
                return words === raw ? refusalWords(raw) : words;
              },
            );
            if (started) setSendingBack(false);
            if (created) onRestarted(created);
            return started;
          }}
          onCancel={() => {
            setSendingBack(false);
            setCancelledSendBack((n) => n + 1);
          }}
        />
      )}
      {/* GRU-FR-CLFA, GRU-FR-NHQE: the runs the act removes are named before it is invoked,
          and their tasks are said to return to the active tasks. */}
      {confirming && (
        <div
          className="graduation-restart"
          role="group"
          aria-label={confirming === "discard" ? "Confirm discard" : "Confirm revert"}
          data-testid="graduation-removal-confirm"
        >
          <p className="graduation-restart__ask">
            {confirming === "discard"
              ? `Discard “${runTitle(run)}”? ${discardStatement(run)}`
              : `Revert “${runTitle(run)}” and end it?`}
            {(confirming === "discard" ? removed : removedByRevert).length > 0 &&
              ` ${removalStatement(confirming === "discard" ? removed : removedByRevert)}`}
          </p>
          <div className="graduation-restart__actions">
            <button
              type="button"
              className="btn btn--sm btn--ghost"
              ref={cancelRef}
              onClick={cancelConfirm}
              disabled={busy}
            >
              Cancel
            </button>
            <button
              type="button"
              className="btn btn--sm btn--danger"
              data-action={confirming}
              disabled={busy}
              onClick={async () => {
                await (confirming === "discard"
                  ? act(
                      "Discarded the run.",
                      () => api.discardGraduationRun(run.id),
                      from("discard"),
                    )
                  : act(
                      "Reverted the run's commits.",
                      () => api.revertGraduationRun(run.id),
                      from("revert"),
                    ));
                setConfirming(null);
              }}
            >
              {confirming === "discard" ? "Discard run" : "Revert run"}
            </button>
          </div>
        </div>
      )}
      {/* GRU-FR-KQPE: beside the row that issued it, where the author is
          looking, rather than at the top of a region they scrolled down. */}
      {/* GRU-FR-BPNJ / OFN-FR-DPIJ: an OpenSpec refusal in its notice. The
          row's Continue is its retry, so the notice offers none. */}
      {refusal && refusalFailure && (
        <div
          className="graduation__error graduation__warning"
          data-testid="graduation-action-refusal"
          ref={refusalRef}
        >
          <OpenSpecFailureNotice
            failure={refusalFailure}
            surface="graduation_run_continue"
            change={run.openspec?.change ?? null}
            location={run.streamId ? { kind: "stream", streamId: run.streamId } : null}
            streamName={run.streamName || undefined}
            frame="The run did not continue."
          />
        </div>
      )}
      {refusal && !refusalFailure && (
        <p
          className="graduation__error graduation__warning"
          role="alert"
          data-testid="graduation-action-refusal"
          ref={refusalRef}
        >
          {refusal}
        </p>
      )}
    </>
  );
}
