/**
 * A move in the work queue (`WQU-work-queue.md` WQU-FR-EVWW, WQU-FR-UHFJ,
 * WQU-FR-UDUT, WQU-FR-LGEC): the preview of its effect, the confirm and the
 * cancel, and the notices of a refused or stale move. The queue writes nothing
 * during the preview, and the core computes the order and the overlaps.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";
import type { FactoryPlan } from "../../state/factoryPlan";
import { showFactoryDone } from "../../state/factoryToasts";
import type { FactoryState, QueueChange, QueuePreview } from "../../types";

/** WQU-FR-UDUT. */
export const STALE_NOTICE = "The plan changed. Make the move again.";

export interface MovePreview {
  change: QueueChange;
  movedId: string;
  /** The plan revision of the answer the move was made on (WQU-FR-UHFJ). */
  planRevision: string;
  answer: QueuePreview | null;
  error: string | null;
  applying: boolean;
}

export interface QueueMove {
  preview: MovePreview | null;
  notice: string | null;
  start: (change: QueueChange, movedId: string) => Promise<void>;
  confirm: () => Promise<void>;
  cancel: () => void;
}

export function useQueueMove({
  state,
  onState,
  onReload,
}: {
  state: FactoryState | null;
  onState: (state: FactoryState) => void;
  onReload: () => void;
}): QueueMove {
  const [preview, setPreview] = useState<MovePreview | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const base = useRef<FactoryState | null>(null);
  const ownWrite = useRef(false);

  // WQU-FR-LGEC: a refresh that arrives while a preview is open closes it.
  useEffect(() => {
    if (ownWrite.current) {
      ownWrite.current = false;
      return;
    }
    if (preview && base.current && state && state !== base.current) {
      setPreview(null);
      setNotice(STALE_NOTICE);
      logInfo(["frontend"], "queue preview closed by a refresh", {});
    }
    // The preview is read through the ref of the state it was made on.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state]);

  const start = useCallback(
    async (change: QueueChange, movedId: string) => {
      if (!state) return;
      base.current = state;
      setNotice(null);
      const shown: MovePreview = {
        change,
        movedId,
        planRevision: state.planRevision,
        answer: null,
        error: null,
        applying: false,
      };
      setPreview(shown);
      try {
        const answer = await api.previewQueueChange(change);
        logInfo(["frontend"], "queue change previewed", { steps: change.length });
        setPreview((p) => (p && p.change === change ? { ...p, answer } : p));
      } catch (e) {
        logWarn(["frontend"], "queue preview refused", { code: factoryErrorCode(e) });
        setPreview((p) => (p && p.change === change ? { ...p, error: factoryErrorMessage(e) } : p));
      }
    },
    [state],
  );

  const confirm = useCallback(async () => {
    if (!preview || preview.applying) return;
    setPreview({ ...preview, applying: true });
    try {
      const next = await api.applyQueueChange(preview.change, preview.planRevision);
      logInfo(["frontend"], "queue change applied", { steps: preview.change.length });
      ownWrite.current = true;
      setPreview(null);
      onState(next);
      showFactoryDone("Queue changed");
    } catch (e) {
      const code = factoryErrorCode(e);
      logWarn(["frontend"], "queue change refused", { code });
      if (code === "stale_plan") {
        // WQU-FR-UDUT: reload, and restore the new order of the plan.
        setPreview(null);
        setNotice(STALE_NOTICE);
        onReload();
        return;
      }
      setPreview({ ...preview, applying: false, error: factoryErrorMessage(e) });
    }
  }, [preview, onState, onReload]);

  const cancel = useCallback(() => {
    setPreview(null);
    logInfo(["frontend"], "queue preview cancelled", {});
  }, []);

  return { preview, notice, start, confirm, cancel };
}

/** The name of a plan item, or its id. */
const nameOf = (plan: FactoryPlan | null, id: string) => plan?.byId.get(id)?.name ?? id;

/** WQU-FR-EVWW / WQU-FR-UHFJ: the preview in place, with Confirm and Cancel. */
export function QueuePreviewPanel({ move, plan }: { move: QueueMove; plan: FactoryPlan | null }) {
  const { preview, notice } = move;
  if (!preview) {
    return notice ? (
      <div className="fac-preview__notice" role="status" data-testid="queue-notice">
        {notice}
      </div>
    ) : null;
  }
  const answer = preview.answer;
  return (
    <div className="fac-preview" data-testid="queue-preview" role="region" aria-label="Move preview">
      {preview.error !== null ? (
        <div className="fac-preview__error" role="alert">
          {preview.error}
        </div>
      ) : !answer ? (
        <div className="fac-preview__line">Computing the effect of the move…</div>
      ) : (
        <>
          <ol className="fac-preview__order" aria-label="New order">
            {answer.order.map((id) => (
              <li
                key={id}
                className="fac-preview__item"
                data-moved={id === preview.movedId ? "true" : undefined}
              >
                {id === preview.movedId ? `moved ▸ ${nameOf(plan, id)}` : nameOf(plan, id)}
              </li>
            ))}
          </ol>
          {answer.addedOverlaps.map((o) => (
            <div key={`${o.items[0]}-${o.items[1]}`} className="fac-preview__warn">
              New overlap: {nameOf(plan, o.items[0])} and {nameOf(plan, o.items[1])} share {o.paths.join(", ")}
            </div>
          ))}
        </>
      )}
      <div className="fac-preview__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={move.cancel}>
          Cancel
        </button>
        <button
          type="button"
          className="btn btn--primary btn--sm"
          disabled={!answer || preview.applying}
          onClick={() => void move.confirm()}
        >
          Confirm
        </button>
      </div>
    </div>
  );
}
