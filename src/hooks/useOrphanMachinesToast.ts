/**
 * The toast of VMs that the startup scan found with no record (RXU-FR-ORPT).
 * The main window alone mounts this hook. The scan runs at the start of the
 * application, so the hook also asks one time for what it can have missed.
 */
import { useEffect } from "react";

import { listOrphanMachines } from "../api/compute";
import { onComputeOrphansFound } from "../computeEvents";
import { logDebug, logWarn } from "../logging";
import { showToast } from "../state/toasts";

export const ORPHAN_MACHINES_KEY = "compute-orphan-machines";

function show(count: number): void {
  if (count <= 0) return;
  logWarn(["frontend", "remote"], "VMs with no record found", { count });
  showToast({
    key: ORPHAN_MACHINES_KEY,
    level: "Warn",
    title: "VMs with no record found",
    body: `${count === 1 ? "1 VM has" : `${count} VMs have`} no record here and can still cost money. See Global settings, in the Compute section.`,
    address: null,
  });
}

export function useOrphanMachinesToast(projectKey: string | null): void {
  useEffect(() => {
    // The opening of a project clears every toast, so the hook waits for one.
    if (projectKey === null) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const unavailable = (reason: unknown) =>
      logDebug(["frontend", "remote"], "orphan VMs not read", { error: String(reason) });
    onComputeOrphansFound((count) => show(count))
      .then((stop) => {
        if (cancelled) {
          stop();
          return;
        }
        unlisten = stop;
        return listOrphanMachines().then((found) => show(found.length));
      })
      .catch(unavailable);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [projectKey]);
}
