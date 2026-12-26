/**
 * One decision of the author on a card (`DCC-decision-cards.md` DCC-FR-RYKK,
 * DCC-FR-EICT, DCC-FR-DHZH): single-flight, with its record and its refusal.
 */
import { useCallback, useRef, useState } from "react";

import { logInfo, logWarn } from "../../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../../state/factoryErrors";

/** What an act answers where the author cancelled it. Nothing was decided. */
export const CANCELLED = Symbol("cancelled");

export interface Decision {
  busy: boolean;
  error: string | null;
  /** Run one act. It answers whether the core took it. */
  decide: (kind: string, act: () => Promise<unknown>, words?: (reason: unknown) => string) => Promise<boolean>;
  setError: (error: string | null) => void;
}

export function useDecision(onDecided: (kind: string) => void): Decision {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const running = useRef(false);
  const done = useRef(onDecided);
  done.current = onDecided;

  const decide = useCallback<Decision["decide"]>(async (kind, act, words = factoryErrorMessage) => {
    if (running.current) return false;
    running.current = true;
    setBusy(true);
    setError(null);
    try {
      if ((await act()) === CANCELLED) return false;
      logInfo(["frontend"], "decided on a card", { kind, outcome: "done" });
      done.current(kind);
      return true;
    } catch (e) {
      logWarn(["frontend"], "decided on a card", { kind, outcome: factoryErrorCode(e) });
      setError(words(e));
      return false;
    } finally {
      running.current = false;
      setBusy(false);
    }
  }, []);

  return { busy, error, decide, setError };
}
