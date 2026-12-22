/**
 * One read of the persisted activity stream for one turn of a run, kept fresh
 * while that turn works
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-TBNE,
 * GRU-FR-QKSY, GRU-FR-YMMF; `../../../specifications/ui/RTL-run-timeline.md`
 * RTL-FR-OWMG, RTL-FR-COWN).
 *
 * The steps of the timeline and the progress line both read through this hook,
 * so they read again at the same moments and keep what they show on a failed
 * read.
 */

import { useEffect, useState } from "react";

import { onGraduationLogRecordsAppended } from "../../events";
import { logDebug } from "../../logging";
import { currentTurnOf, turnHasEnded, type TurnRef } from "../../state/graduation";
import type { GraduationRun } from "../../types";

/**
 * RTL-FR-COWN / GRU-FR-YMMF: a page that says the stream could not be read. A
 * reader throws it, so the held value stays, and the log names the status.
 */
export class TurnReadUnavailable extends Error {
  constructor(readonly status: string) {
    super(`the activity stream answered ${status}`);
    this.name = "TurnReadUnavailable";
  }
}

/** The read of one turn: the run, its phase and its pass. */
export type TurnReader<T> = (runId: string, phaseId: string, pass: number) => Promise<T>;

/**
 * RTL-FR-OWMG / GRU-FR-YMMF: the value `reader` gives for one turn of the run:
 * the current one, or the one that `of` names. A null `of` reads nothing.
 *
 * Read when the run is selected, when its state, phase or pass changes, and,
 * while that turn works, on an append of the activity stream. A read that fails
 * leaves the value as it was (RTL-FR-COWN). A read that returns a value `same`
 * as the held one changes nothing on screen. One read runs at a time, and an
 * append that arrives during it asks for one more. `what` names the value in
 * the debug log of a failed read.
 *
 * `reader` and `same` must be stable (module-level functions).
 */
export function useTurnRead<T>(
  run: GraduationRun,
  reader: TurnReader<T>,
  same: (a: T, b: T) => boolean,
  what: string,
  of?: TurnRef | null,
): T | null {
  const now = currentTurnOf(run);
  const turn = of === undefined ? now : of;
  const runId = run.id;
  const phaseId = turn?.phaseId ?? null;
  const pass = turn?.pass ?? null;
  // Only the turn that works appends records to its own steps.
  const live = !turnHasEnded(run) && phaseId === now?.phaseId && pass === now?.pass;
  const [held, setHeld] = useState<{ key: string; value: T } | null>(null);
  const key = `${runId}|${phaseId}|${pass}`;

  useEffect(() => {
    if (phaseId === null || pass === null) return undefined;
    let cancelled = false;
    let running = false;
    let again = false;
    const read = () => {
      // An append that arrives after the cleanup reads nothing.
      if (cancelled) return;
      if (running) {
        again = true;
        return;
      }
      running = true;
      void reader(runId, phaseId, pass)
        .then((value) => {
          if (cancelled) return;
          // RTL-FR-COWN: a read that returns what is held changes nothing on
          // screen. An agent that streams appends many records each second.
          setHeld((prev) =>
            prev !== null && prev.key === key && same(prev.value, value)
              ? prev
              : { key, value },
          );
        })
        .catch((error: unknown) => {
          // The cause is a status or "read_failed", never the error text: a
          // backend error can carry a path or agent text.
          const cause = error instanceof TurnReadUnavailable ? error.status : "read_failed";
          logDebug(["frontend"], `a run's ${what} could not be read`, {
            runId,
            phaseId,
            pass,
            cause,
          });
        })
        .finally(() => {
          running = false;
          if (again && !cancelled) {
            again = false;
            read();
          }
        });
    };
    read();
    let unlisten: (() => void) | null = null;
    if (live) {
      void onGraduationLogRecordsAppended((payload) => {
        if (payload.runId === runId && payload.stream === "activity") read();
      }).then((off) => {
        if (cancelled) off();
        else unlisten = off;
      });
    }
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // `run.state` is in the list on purpose: a state change that keeps the
    // phase and the pass still reads again (RTL-FR-OWMG).
  }, [runId, phaseId, pass, run.state, live, key, reader, same, what]);

  // GRU-FR-TBNE: a new turn starts empty, so what was read for another turn is
  // never shown.
  return held && held.key === key ? held.value : null;
}
