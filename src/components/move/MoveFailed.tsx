/**
 * A move that did not end well, and two copies that both changed
 * (`../../../specifications/ui/MPU-move-project-ui.md` MPU-FR-KVHF,
 * MPU-FR-LRGE).
 */
import { useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import type { MoveFailure } from "../../types";
import { MoveDifferences } from "./MoveParts";
import { blockerText } from "./moveText";
import { failureOf } from "./useMove";

interface MoveFailedProps {
  failure: MoveFailure;
  /** The project is on the destination, and this window did not open it. */
  isThere: boolean;
  /** What the author calls the destination. */
  place: string;
  source: string;
  /** The VM that this move made. It stays. */
  vm: { name: string; price: string } | null;
  onDeleteVm: () => Promise<void>;
  onRetry: () => void;
  onNewFolder: () => void;
  onBack: () => void;
  onClose: () => void;
}

export function MoveFailed({
  failure,
  isThere,
  place,
  source,
  vm,
  onDeleteVm,
  onRetry,
  onNewFolder,
  onBack,
  onClose,
}: MoveFailedProps) {
  const { diverged = [], blockers = [], copy } = failure;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const attempt = async (what: string, work: () => Promise<unknown>) => {
    if (busy) return false;
    setBusy(true);
    setError("");
    try {
      await work();
      return true;
    } catch (reason) {
      const why = failureOf(reason);
      logWarn(["frontend", "remote"], "an act after a failed move did not work", {
        what,
        code: why.code,
      });
      setError(why.message);
      return false;
    } finally {
      setBusy(false);
    }
  };
  const openCopy = async () => {
    if (copy && (await attempt("open_copy", () => api.openProjectWindow(copy)))) onClose();
  };

  return (
    <>
      <div className="modal__body env-dialog__scroll move-body">
        {diverged.length > 0 ? (
          <>
            <p className="env-lead" role="alert">
              Both copies changed, so Synthesis does not join them. It can put this one in a new
              folder beside the other.
            </p>
            <MoveDifferences differences={diverged} from={source} to={place} />
            <p className="env-note">To join the copies, push and merge the branches with Git first.</p>
          </>
        ) : (
          <>
            <p className="env-note env-note--error" role="alert">
              {failure.message}
            </p>
            {blockers.length > 0 && (
              <ul className="env-left">
                {blockers.map((one, at) => (
                  <li key={`${one.kind}:${one.runId ?? at}`}>{blockerText(one).title}</li>
                ))}
              </ul>
            )}
            <p className="env-note">
              {isThere
                ? `The project is on ${place}, and this window still shows the copy on ${source}.`
                : `The project is still on ${source}, and it did not change.`}
            </p>
          </>
        )}
        {vm && (
          <div className="move-chosen">
            <span className="move-chosen__name">{vm.name}</span>
            <span className="move-chosen__note">The VM stays and costs {vm.price}.</span>
            <button
              type="button"
              className="btn btn--danger btn--sm"
              aria-disabled={busy}
              onClick={() => void attempt("delete_vm", onDeleteVm).then((done) => done && onBack())}
            >
              Delete the VM
            </button>
          </div>
        )}
        {error && (
          <p className="env-note env-note--error" role="alert">
            {error}
          </p>
        )}
      </div>
      <div className="modal__actions">
        <button type="button" className="btn btn--ghost btn--sm" onClick={onBack}>
          {diverged.length > 0 ? "Cancel" : isThere ? "Close" : "Back"}
        </button>
        {copy && (
          <button type="button" className="btn btn--default btn--sm" onClick={() => void openCopy()}>
            Open the copy on {place}
          </button>
        )}
        {diverged.length > 0 ? (
          <button type="button" className="btn btn--primary btn--sm" onClick={onNewFolder}>
            Move to a new folder
          </button>
        ) : (
          <button type="button" className="btn btn--primary btn--sm" onClick={onRetry}>
            Try again
          </button>
        )}
      </div>
    </>
  );
}
