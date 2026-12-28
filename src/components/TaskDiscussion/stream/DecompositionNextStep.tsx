/**
 * The What next? row below the newest decided new-task card
 * (`DCR-task-change-review.md` DCR-FR-KNDA, DCR-FR-UVMY, DCR-FR-BELO,
 * DCR-FR-WRQT, DCR-FR-PBDD, DCR-FR-TOOT, DCR-FR-FKNQ).
 */
import { useState } from "react";

import * as api from "../../../api";
import { logInfo, logWarn } from "../../../logging";
import type { NewTaskProposal } from "../../../types";
import { newTaskMessage } from "../messages";
import { askForNextTask } from "./decompositionDispatch";

export function DecompositionNextStep({
  newest,
  accepted,
  blocked,
  onDone,
}: {
  /** The newest decided proposal of the set. */
  newest: NewTaskProposal;
  /** DCR-FR-WRQT: the accepted proposals; Confirm is offered for one or more. */
  accepted: readonly NewTaskProposal[];
  /** DCR-FR-PBDD: why the original task takes no confirmation, or null. */
  blocked: string | null;
  /** DCR-FR-FKNQ: the row is gone, so the card takes focus. */
  onDone?: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [asked, setAsked] = useState(false);

  const confirm = () => {
    setBusy(true);
    setError(null);
    api.confirmTaskDecomposition(newest.draftId).then(
      () => {
        setBusy(false);
        logInfo(["frontend"], "decomposition confirmed", { taskId: newest.draftId });
        onDone?.();
      },
      (e: unknown) => {
        setBusy(false);
        setError(newTaskMessage(e, "The decomposition could not be confirmed. Nothing was changed."));
        logWarn(["frontend"], "decomposition could not be confirmed", {
          taskId: newest.draftId,
          error: String(e).slice(0, 80),
        });
      },
    );
  };

  const ask = () => {
    setBusy(true);
    void askForNextTask(newest).then((n) => {
      setBusy(false);
      setAsked(n > 0);
      if (n > 0) onDone?.();
      if (n === 0) setError("No agent could be asked. Write to the agent in the discussion.");
    });
  };

  return (
    <div className="dds-next-step" role="group" aria-label="What next?" data-testid="decomposition-next-step">
      <span className="dds-next-step__label">What next?</span>
      <div className="dds-next-step__actions">
        <button type="button" className="btn btn--sm" disabled={busy || asked} onClick={ask}>
          Ask for next change
        </button>
        {accepted.length > 0 && (
          <button
            type="button"
            className="btn btn--primary btn--sm"
            disabled={busy || blocked !== null}
            onClick={confirm}
          >
            Confirm decomposition done
          </button>
        )}
      </div>
      {accepted.length > 0 && blocked !== null && (
        <p className="dds-next-step__reason">{blocked}</p>
      )}
      {error !== null && (
        <p className="dds-next-step__error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
