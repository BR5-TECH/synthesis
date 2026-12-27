/**
 * One loader of a Factory surface outside the Dashboard: the HLD editor
 * (`HLE-hld-editor.md` HLE-FR-FJSB) and the roadmap proposal tab
 * (`RMP-roadmap-proposal.md` RMP-FR-RBLK).
 *
 * It reads while `enabled`, again on each of its events, and again when its
 * `key` changes. An answer that a later read overtook is dropped. A refusal
 * keeps the last data and sets `error`; the log carries the code alone. The
 * data and the error of one key never show under another key: a new key
 * starts with no data and no error.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import { onGraduationRunChanged, onMapPlanProposalsChanged } from "../../events";
import * as factoryEvents from "../../factoryEvents";
import { logWarn } from "../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";

/** The events that a loader can follow. */
export type FactoryLoadEvent = "factory" | "hld" | "run" | "maintainer" | "intake" | "proposals";

export interface FactoryLoad<T> {
  data: T | null;
  error: string | null;
  refresh: () => void;
}

export function useFactoryLoad<T>(
  name: string,
  load: () => Promise<T>,
  options: { enabled: boolean; key?: string; events?: readonly FactoryLoadEvent[] },
): FactoryLoad<T> {
  const { enabled, key = "", events = [] } = options;
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  // The key of the data and the error held now. A change of key drops both in
  // the same render, so the surface never shows the answer of the old key.
  const [heldKey, setHeldKey] = useState(key);
  if (heldKey !== key) {
    setHeldKey(key);
    setData(null);
    setError(null);
  }
  const seq = useRef(0);
  const loadRef = useRef(load);
  loadRef.current = load;
  const keyRef = useRef(key);
  keyRef.current = key;

  const refresh = useCallback(() => {
    const mine = ++seq.current;
    const at = keyRef.current;
    // A promise chain, so a call that throws at once is a refusal too.
    Promise.resolve()
      .then(() => loadRef.current())
      .then(
        (next) => {
          if (mine !== seq.current || at !== keyRef.current) return;
          setData(next ?? null);
          setError(null);
        },
        (e: unknown) => {
          if (mine !== seq.current || at !== keyRef.current) return;
          logWarn(["frontend"], "factory surface read failed", { loader: name, code: factoryErrorCode(e) });
          setError(factoryErrorMessage(e));
        },
      );
  }, [name]);

  useEffect(() => {
    if (!enabled) {
      seq.current += 1;
      return;
    }
    refresh();
  }, [enabled, key, refresh]);

  const eventKey = events.join(",");
  useEffect(() => {
    if (!enabled || eventKey === "") return;
    const pending: Promise<() => void>[] = [];
    if (eventKey.includes("factory")) pending.push(factoryEvents.onFactoryChanged(() => refresh()));
    if (eventKey.includes("hld")) pending.push(factoryEvents.onHldIndexChanged(() => refresh()));
    if (eventKey.includes("maintainer")) pending.push(factoryEvents.onMaintainerActionsChanged(() => refresh()));
    if (eventKey.includes("intake")) pending.push(factoryEvents.onIntakeChanged(() => refresh()));
    if (eventKey.includes("proposals")) pending.push(onMapPlanProposalsChanged(() => refresh()));
    // MGD-FR-IACG: `"graduation run changed"`.
    if (eventKey.includes("run")) pending.push(onGraduationRunChanged(() => refresh()));
    return () => {
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
  }, [enabled, eventKey, refresh]);

  // A view that goes drops the answer of a read in flight.
  useEffect(() => () => void (seq.current += 1), []);

  return { data, error, refresh };
}
