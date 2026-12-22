/**
 * The small parts that the pass strip, the timeline and the ledgers share
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-UEBR, RTL-FR-AEKL,
 * RTL-FR-BJWX, RTL-FR-HGAS).
 */

import { stepStateLabel, type EntryState, type StepState } from "../../state/graduation";
import { stagesWithLogAccess } from "../../state/graduation/logScopes";
import { stageDescriptorsFor } from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { Icon } from "../icons";

/**
 * RTL-FR-UEBR: the mark of one entry. It repeats what the words beside it say,
 * so assistive technology does not read it.
 */
export function EntryMark({ state }: { state: EntryState }) {
  return (
    <span className="run-tl__mark" data-state={state} aria-hidden="true">
      {state === "working" ? (
        <span className="dot dot--live" />
      ) : state === "done" ? (
        <Icon.Check size={12} />
      ) : state === "revise" ? (
        <Icon.Restart size={12} />
      ) : state === "question" ? (
        <Icon.Diamond size={14} />
      ) : state === "failed" ? (
        <Icon.ErrorCircle size={14} />
      ) : state === "stopped" || state === "blocked" ? (
        <Icon.Pause size={12} />
      ) : null}
    </span>
  );
}

/** RTL-FR-UEBR, RTL-FR-MQEN: the mark of one step, with its state in words. */
export function StepMark({ state }: { state: StepState }) {
  return (
    <>
      <span className="run-tl__step-mark" data-state={state} aria-hidden="true">
        {state === "active" ? (
          <span className="dot dot--live" />
        ) : state === "done" ? (
          <Icon.Check size={14} />
        ) : state === "skipped" ? (
          <Icon.Minus size={14} />
        ) : state === "asked" ? (
          <Icon.Diamond size={14} />
        ) : state === "not_finished" ? (
          <Icon.Pause size={12} />
        ) : null}
      </span>
      <span className="sr-only">{stepStateLabel(state)}: </span>
    </>
  );
}

/** RTL-FR-BJWX: finding and conflict IDs, each a tag in the meta mono style. */
export function IdTags({
  ids,
  resolved,
}: {
  ids: readonly string[];
  /** RTL-FR-CSZH: the IDs of resolved findings. */
  resolved?: ReadonlySet<string>;
}) {
  if (ids.length === 0) return null;
  return (
    <span className="run-tl__tags">
      {ids.map((id) => (
        <span
          key={id}
          className="run-tl__tag t-meta"
          data-resolved={resolved?.has(id) ? "true" : undefined}
        >
          {id}
          {resolved?.has(id) ? (
            <>
              <Icon.Check size={10} />
              <span className="sr-only"> resolved</span>
            </>
          ) : null}
        </span>
      ))}
    </span>
  );
}

/**
 * RTL-FR-HGAS, GRU-FR-TQJW, GRU-FR-VKPD: the control that opens the log of one
 * phase. One that holds no log stays reachable, says so, and opens nothing.
 */
export function LogControl({
  run,
  stageId,
  name,
  pass = null,
  onActivateStage,
}: {
  run: GraduationRun;
  stageId: string;
  /** What the log is of, for the accessible name: `pass 2 review`. */
  name: string;
  /** The pass whose log it opens, or null for the queue and the end. */
  pass?: number | null;
  onActivateStage: (stageId: string, pass?: number | null) => void;
}) {
  const stage = stagesWithLogAccess(stageDescriptorsFor(run), run.logs).find(
    (held) => held.id === stageId,
  );
  if (!stage) return null;
  const reason = stage.activatable ? null : (stage.disabledReason ?? null);
  return (
    <button
      type="button"
      className="btn btn--ghost btn--sm run-tl__log"
      aria-label={reason ? `Log of ${name}. ${reason}` : `Log of ${name}`}
      aria-disabled={reason ? true : undefined}
      title={reason ?? undefined}
      data-testid={`run-timeline-log-${stageId}`}
      onClick={(event) => {
        // GLW-FR-OOYK: WebKit does not focus a button on a click, and the log
        // window returns the focus to where it was when it opened.
        event.currentTarget.focus();
        if (!reason) onActivateStage(stageId, pass);
      }}
    >
      Log
    </button>
  );
}
