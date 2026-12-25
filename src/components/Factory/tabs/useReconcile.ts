/**
 * The reads and the actions of the Reconcile tab (`RCT-reconcile-tab.md`
 * RCT-FR-IUFN, RCT-FR-QDRB, RCT-FR-CEXK, RCT-FR-KJIH): the open findings, read
 * when the tab opens and on `"reconcile findings changed"`, whether a pass
 * runs, and the dismiss and the start of a pass.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../../api";
import { onReconcileFindingsChanged } from "../../../factoryEvents";
import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";
import { showFactoryDone, showFactoryRefusal } from "../../../state/factoryToasts";
import type { ReconcileFinding } from "../../../types";

export interface Reconcile {
  findings: ReconcileFinding[] | null;
  /** RCT-FR-IMHM: the count of the items in sync of the last pass. */
  inSync: number;
  error: string | null;
  running: boolean;
  busy: boolean;
  refresh: () => void;
  start: () => Promise<void>;
  dismiss: (finding: ReconcileFinding) => Promise<void>;
}

export function useReconcile(): Reconcile {
  const [findings, setFindings] = useState<ReconcileFinding[] | null>(null);
  const [inSync, setInSync] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const seq = useRef(0);

  const refresh = useCallback(() => {
    const mine = ++seq.current;
    Promise.resolve()
      .then(() => api.listReconcileFindings())
      .then(
        (next) => {
          if (mine !== seq.current) return;
          setFindings(next.findings);
          setInSync(next.inSync);
          setError(null);
        },
        (e: unknown) => {
          if (mine !== seq.current) return;
          logWarn(["frontend"], "reconcile findings read failed", { code: factoryErrorCode(e) });
          setError(factoryErrorMessage(e));
        },
      );
  }, []);

  // RCT-FR-IUFN.
  useEffect(() => {
    refresh();
    const pending = onReconcileFindingsChanged((payload) => {
      setRunning(payload.running);
      refresh();
    });
    return () => {
      seq.current += 1;
      void pending.then((un) => un()).catch(() => {});
    };
  }, [refresh]);

  // RCT-FR-CEXK / RCT-FR-KJIH.
  const start = useCallback(async () => {
    setBusy(true);
    try {
      const result = await api.startReconcile();
      logInfo(["frontend"], "reconcile started", { started: result.started });
      if (result.started) {
        setRunning(true);
        showFactoryDone("Reconcile started");
      } else {
        showFactoryDone("Nothing to reconcile now", "A pass runs, or no merge waits.");
      }
    } catch (e) {
      logWarn(["frontend"], "reconcile start refused", { code: factoryErrorCode(e) });
      showFactoryRefusal("Reconcile not started", e);
    } finally {
      setBusy(false);
    }
  }, []);

  // RCT-FR-QDRB / RCT-FR-HLIO / RCT-FR-IMHM / RCT-FR-KJIH.
  const dismiss = useCallback(async (finding: ReconcileFinding) => {
    setBusy(true);
    try {
      const next = await api.dismissReconcileFinding(finding.id);
      logInfo(["frontend"], "reconcile finding dismissed", { findingId: finding.id, kind: finding.kind });
      setFindings(next);
      showFactoryDone(finding.kind === "off_hld" ? "Kept off-HLD" : "Finding dismissed");
    } catch (e) {
      logWarn(["frontend"], "reconcile finding dismiss refused", { findingId: finding.id, code: factoryErrorCode(e) });
      showFactoryRefusal("Finding not dismissed", e);
    } finally {
      setBusy(false);
    }
  }, []);

  return { findings, inSync, error, running, busy, refresh, start, dismiss };
}
