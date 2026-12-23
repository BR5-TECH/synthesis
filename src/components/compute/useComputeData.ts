/**
 * The providers and the machines, read again on each change of them.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { onComputeChanged } from "../../computeEvents";
import { logWarn } from "../../logging";
import type { ComputeMachine } from "../../types/compute";
import { computeErrorCode } from "./computeText";

/** Call `handler` on each `compute-changed` event while mounted. */
export function useComputeChanged(handler: () => void): void {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    onComputeChanged(() => latest.current())
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((reason) => {
        logWarn(["frontend", "remote"], "compute events not available", { error: String(reason) });
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
}

/** The held VMs. `enabled` is false where no VM is of interest. */
export function useComputeMachines(enabled: boolean): [ComputeMachine[], () => void] {
  const [machines, setMachines] = useState<ComputeMachine[]>([]);
  const reload = useCallback(() => {
    if (!enabled) return;
    api
      .listComputeMachines()
      .then((loaded) => setMachines(loaded))
      .catch((reason) => {
        logWarn(["frontend", "remote"], "compute machines could not be read", {
          code: computeErrorCode(reason),
        });
      });
  }, [enabled]);
  useEffect(() => reload(), [reload]);
  useComputeChanged(reload);
  return [machines, reload];
}
