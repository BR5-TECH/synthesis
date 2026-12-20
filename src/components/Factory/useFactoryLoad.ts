/**
 * One loader of a Factory surface outside the Dashboard: the HLD editor
 * (`HLE-hld-editor.md` HLE-FR-FJSB) and the roadmap proposal tab
 * (`RMP-roadmap-proposal.md` RMP-FR-RBLK).
 *
 * It reads while `enabled`, again on each of its events, and again when its
 * `key` changes. An answer that a later read overtook is dropped. A refusal
 * keeps the last data and sets `error`; the log carries the code alone.
 */
import { useCallback, useEffect, useRef, useState } from "react";

import * as factoryEvents from "../../factoryEvents";
import { logWarn } from "../../logging";
import { factoryErrorCode, factoryErrorMessage } from "../../state/factoryErrors";

/** The events that a loader can follow. */
export type FactoryLoadEvent = "factory" | "hld";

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
  const seq = useRef(0);
  const loadRef = useRef(load);
  loadRef.current = load;

  const refresh = useCallback(() => {
    const mine = ++seq.current;
    // A promise chain, so a call that throws at once is a refusal too.
    Promise.resolve()
      .then(() => loadRef.current())
      .then(
        (next) => {
          if (mine !== seq.current) return;
          setData(next ?? null);
          setError(null);
        },
        (e: unknown) => {
          if (mine !== seq.current) return;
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
    return () => {
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
  }, [enabled, eventKey, refresh]);

  // A view that goes drops the answer of a read in flight.
  useEffect(() => () => void (seq.current += 1), []);

  return { data, error, refresh };
}
