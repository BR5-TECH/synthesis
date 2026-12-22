/**
 * The outline of the selected scope, kept fresh while the run grows
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-SQVR).
 */

import { useEffect, useRef, useState } from "react";

import { readGraduationLogOutline } from "../../api";
import { onGraduationLogRecordsAppended } from "../../events";
import { logDebug } from "../../logging";
import { scopeKey, scopeOf, type LogScopeEntry } from "../../state/graduation/logScopes";
import type { GraduationLogOutline } from "../../types";
import { ACTIVITY_STREAM, answersFor } from "./pages";

/**
 * The newest outline that was read for the scope, or null before the first. A
 * read that fails leaves it as it was. One read runs at a time, and a growth
 * during it asks for one more.
 */
export function useLogOutline(
  runId: string,
  phaseId: string,
  entry: LogScopeEntry | null,
  runState: string,
): GraduationLogOutline | null {
  const key = scopeKey(runId, phaseId, entry);
  const [held, setHeld] = useState<{ key: string; outline: GraduationLogOutline } | null>(null);
  const entryRef = useRef(entry);
  entryRef.current = entry;

  useEffect(() => {
    const selected = entryRef.current;
    if (!selected) return undefined;
    let cancelled = false;
    let running = false;
    let again = false;
    const read = () => {
      if (cancelled) return;
      if (running) {
        again = true;
        return;
      }
      running = true;
      readGraduationLogOutline({ runId, phaseId, pass: scopeOf(selected) })
        .then((outline) => {
          const known = outline.status === "available" || outline.status === "empty";
          if (cancelled || !known || !answersFor(outline, { runId, phaseId, entry: selected })) {
            return;
          }
          setHeld({ key, outline });
        })
        .catch(() => {
          logDebug(["frontend"], "the outline of a run log could not be read", { runId, phaseId });
        })
        .finally(() => {
          running = false;
          if (again) {
            again = false;
            read();
          }
        });
    };
    read();
    let unlisten: (() => void) | null = null;
    void onGraduationLogRecordsAppended((payload) => {
      if (payload.runId === runId && payload.stream === ACTIVITY_STREAM) read();
    }).then((off) => {
      if (cancelled) off();
      else unlisten = off;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // `runState` is in the list on purpose: a turn that ends can write nothing.
  }, [runId, phaseId, key, runState]);

  return held && held.key === key ? held.outline : null;
}
