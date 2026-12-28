/**
 * The controls a rail row carries
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-XQVG).
 *
 * Every control here is offered only where the backend accepts the operation
 * behind it, so a control the author can reach is never one whose only outcome
 * is a refusal.
 *
 * They all stand in **one cluster** and in one treatment — the same button
 * form, the same size, and the same icon-with-accessible-name-and-tooltip
 * convention — so a row reads as a run and its controls rather than as a run
 * and three visitors. A control the run's state does not offer is absent from
 * the row rather than rendered dead, and every one of them states in words what
 * it does and, where it holds a value, what that value is (GRU-FR-NBRO).
 */

import { useEffect, useRef } from "react";

import {
  runTitle,
  canArchive,
  canContinue,
  canPause,
  canReorder,
  canRestart,
  canSetAutoStart,
  isResume,
  RESTART_TOOLTIP,
  restartLabel,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { Icon } from "../icons";

/** The one class every control of the cluster carries. */
const CONTROL = "btn btn--icon btn--sm btn--ghost graduation__archive";

/** GRU-FR-FLGH: a place counted from zero, and how many runs wait in the queue. */
export interface QueuePlace {
  position: number;
  count: number;
}

export interface RowActionsProps {
  run: GraduationRun;
  busy: boolean;
  onPause: () => void;
  onContinue: () => void;
  onAutoStart: (enabled: boolean) => void;
  /** GRU-FR-FLGH: where the run stands among the queued runs of its queue. */
  place: QueuePlace | null;
  onMove: (to: number) => void;
  onArchive: (archived: boolean) => void;
  /** GRT-FR-AMHS: open the restart confirmation for this run. */
  onRestart: () => void;
}

export function RowActions({
  run,
  busy,
  onPause,
  onContinue,
  onAutoStart,
  place,
  onMove,
  onArchive,
  onRestart,
}: RowActionsProps) {
  // GRU-FR-FLGH: the controls are disabled while the move runs, which drops the
  // focus. It comes back to the same control, or to the other one at an end.
  const clusterRef = useRef<HTMLSpanElement>(null);
  const movedRef = useRef<"up" | "down" | null>(null);
  useEffect(() => {
    if (busy || !movedRef.current) return;
    const other = movedRef.current === "up" ? "down" : "up";
    const at = (move: string) =>
      clusterRef.current?.querySelector<HTMLElement>(`[data-move="${move}"]:not(:disabled)`);
    const target = at(movedRef.current) ?? at(other);
    movedRef.current = null;
    const active = document.activeElement;
    if (active === document.body || clusterRef.current?.contains(active)) target?.focus();
  }, [busy, place?.position]);
  const move = (direction: "up" | "down", to: number) => {
    movedRef.current = direction;
    onMove(to);
  };
  // Named for the run, because the rail draws one cluster per row and a column
  // of controls all called "Pause" says nothing about which run each acts on.
  const name = runTitle(run);
  return (
    <span className="graduation__cluster" ref={clusterRef}>
      {canPause(run) && (
        <button
          type="button"
          className={CONTROL}
          disabled={busy}
          onClick={onPause}
          aria-label={`Pause “${name}”`}
          title="Pause: stops the turn this run is doing now. The run keeps its work stream and its project slot, so the runs behind it wait. Its stage, its change set and its checkpoint are kept."
        >
          <Icon.Pause size={12} />
        </button>
      )}
      {canContinue(run) && (
        <button
          type="button"
          className={CONTROL}
          disabled={busy}
          onClick={onContinue}
          aria-label={`${isResume(run) ? "Resume" : "Continue"} “${name}”`}
          title="Continues this run at once, because it still holds its work stream and its project slot. Nothing running now is interrupted."
        >
          <Icon.Resume size={12} />
        </button>
      )}
      {place && place.count > 1 && canReorder(run) && (
        <span className="graduation__reorder">
          <button
            type="button"
            className={CONTROL}
            data-move="up"
            disabled={busy || place.position === 0}
            onClick={() => move("up", place.position - 1)}
            aria-label={`Move “${name}” earlier in its queue`}
            title="Move earlier: this run starts before the run above it in the same queue."
          >
            <Icon.MoveUp size={11} />
          </button>
          <button
            type="button"
            className={CONTROL}
            data-move="down"
            disabled={busy || place.position >= place.count - 1}
            onClick={() => move("down", place.position + 1)}
            aria-label={`Move “${name}” later in its queue`}
            title="Move later: this run starts after the run below it in the same queue."
          >
            <Icon.MoveDown size={11} />
          </button>
        </span>
      )}
      {canSetAutoStart(run) && (
        <button
          type="button"
          className={`${CONTROL} graduation__auto-start`}
          // The value in words rather than in the mark alone, so nothing about
          // it has to be read out of a fill or a colour.
          aria-label={
            run.autoStart
              ? `Auto-start is on for “${name}”. Turn it off`
              : `Auto-start is off for “${name}”. Turn it on`
          }
          title={
            run.autoStart
              ? "Auto-start on: this run's stream starts it when it reaches it. Activate to turn auto-start off."
              : "Auto-start off: this run stays in its place and its stream starts the runs behind it instead. Activate to turn auto-start on."
          }
          data-auto-start={run.autoStart ? "on" : "off"}
          disabled={busy}
          onClick={() => onAutoStart(!run.autoStart)}
        >
          {run.autoStart ? (
            <Icon.AutoStartOn size={12} />
          ) : (
            <Icon.AutoStartOff size={12} />
          )}
        </button>
      )}
      {/* GRT-FR-CTNO / GRT-FR-AMHS: the rail's way to the one restart act. It
          selects the run and opens the confirmation in the run region. */}
      {canRestart(run) && (
        <button
          type="button"
          className={CONTROL}
          disabled={busy}
          onClick={onRestart}
          aria-label={restartLabel(run)}
          title={RESTART_TOOLTIP}
        >
          <Icon.Restart size={12} />
        </button>
      )}
      {canArchive() && (
        <button
          type="button"
          className={CONTROL}
          disabled={busy}
          onClick={() => onArchive(!run.archived)}
          aria-label={
            run.archived ? `Restore “${name}”` : `Archive “${name}”`
          }
          // Archiving is a filing act and nothing else, and the control says so
          // where the question is asked: an author who files a run that is
          // working must never be left wondering whether they stopped it.
          title={
            run.archived
              ? "Restore: returns the run to the view its state puts it in."
              : "Archive: hides the run from this list. It does not stop it, change its state, release the stream it is holding, or delete it."
          }
        >
          {run.archived ? <Icon.Unarchive size={12} /> : <Icon.Archive size={12} />}
        </button>
      )}
    </span>
  );
}
