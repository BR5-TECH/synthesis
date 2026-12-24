/**
 * One sign-in to AWS in the browser (RXU-FR-BNKL, RXU-FR-EWSH, RXU-FR-GEYG).
 * The form and the row of a provider use it.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as api from "../../api";
import { logInfo, logWarn } from "../../logging";
import type { ComputeSignIn } from "../../types/compute";
import { computeErrorCode, computeErrorMessage } from "./computeText";

const cancel = () => {
  api.cancelComputeSignIn().catch((reason) => {
    logWarn(["frontend", "remote"], "compute sign-in not cancelled", {
      code: computeErrorCode(reason),
    });
  });
};

export function useAwsSignIn() {
  const [waiting, setWaiting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const running = useRef(false);

  // A surface that closes leaves no sign-in that waits.
  useEffect(
    () => () => {
      if (running.current) cancel();
    },
    [],
  );

  /** `null` where the sign-in did not complete. */
  const signIn = useCallback(
    async (startUrl: string, region: string): Promise<ComputeSignIn | null> => {
      if (running.current) return null;
      running.current = true;
      setWaiting(true);
      setError(null);
      try {
        const done = await api.startComputeSignIn(startUrl, region);
        logInfo(["frontend", "remote"], "compute sign-in completed", {
          accounts: done.accounts.length,
        });
        return done;
      } catch (reason) {
        const code = computeErrorCode(reason);
        logWarn(["frontend", "remote"], "compute sign-in not completed", { code });
        if (code !== "cancelled") setError(computeErrorMessage(reason));
        return null;
      } finally {
        running.current = false;
        setWaiting(false);
      }
    },
    [],
  );

  return { waiting, error, signIn, cancel };
}
