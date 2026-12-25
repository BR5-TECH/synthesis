/**
 * Where a run goes, and what to do where no executor can take it
 * (`../../../specifications/ui/GSD-graduation-start-dialog.md` GSD-FR-EXFL,
 * GSD-FR-KWLM).
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logDebug, logInfo } from "../../logging";
import type { ExecutorView } from "../../types/compute";
import { AddMachineModal } from "../compute/AddMachineModal";
import { computeErrorCode, formatHourly } from "../compute/computeText";
import { useComputeChanged } from "../compute/useComputeData";

/** The executors of the pool, where it holds a provider. */
function usePoolWithProvider(): [readonly ExecutorView[], () => void] {
  const [executors, setExecutors] = useState<readonly ExecutorView[]>([]);
  /** The last read. The answer of an earlier one does not replace a newer one. */
  const latest = useRef(0);
  const load = useCallback(() => {
    const turn = ++latest.current;
    void Promise.resolve()
      .then(() => api.loadExecutorPool())
      .then((state) => {
        if (turn !== latest.current) return;
        const found = state?.executors ?? [];
        setExecutors(found.some((one) => one.providerId !== null) ? found : []);
      })
      .catch((reason: unknown) => {
        logDebug(["frontend", "remote"], "the executors of a start could not be read", {
          code: computeErrorCode(reason),
        });
        if (turn === latest.current) setExecutors([]);
      });
  }, []);
  useEffect(() => load(), [load]);
  useComputeChanged(load);
  return [executors, load];
}

interface RunExecutorNoteProps {
  /** GSD-FR-EXFL: the run waits for an executor. */
  waits: boolean;
  /** GSD-FR-KWLM: the run starts now, on an executor that the dialog can name. */
  names: boolean;
  disabled: boolean;
  /** The pool changed, so the capacity can be another one. */
  onAdded: () => void;
}

export function RunExecutorNote({ waits, names, disabled, onAdded }: RunExecutorNoteProps) {
  const [executors, load] = usePoolWithProvider();
  const [adding, setAdding] = useState(false);
  // EXP-FR-PLAC: the first one with room.
  const next = executors.find((one) => one.state === "ready");
  return (
    <>
      {waits ? (
        <div className="graduation-start__notice" data-testid="graduation-start-executor-wait">
          Every executor of the project is in use or does not answer. The run waits for a free
          executor.
          <div className="env-actions graduation-start__act">
            <button
              type="button"
              className="btn btn--default btn--sm"
              disabled={disabled}
              onClick={(event) => {
                // WebKit does not focus a clicked button, and the flow gives the
                // focus back to the element that had it.
                event.currentTarget.focus();
                setAdding(true);
              }}
            >
              Add a machine…
            </button>
          </div>
        </div>
      ) : (
        names &&
        next && (
          <p className="t-ui-xs graduation-start__note" data-testid="graduation-start-executor">
            The run goes to {next.label} now
            {next.kind === "vm_provider" && next.price
              ? `, at ${formatHourly(next.price.hourly, next.price.currency)} for its VM`
              : ""}
            .
          </p>
        )
      )}
      {adding && (
        <AddMachineModal
          onClose={() => setAdding(false)}
          onAdded={(provider) => {
            logInfo(["frontend", "remote"], "a machine was added from the start dialog", {
              kind: provider.kind,
            });
            setAdding(false);
            load();
            onAdded();
          }}
        />
      )}
    </>
  );
}
