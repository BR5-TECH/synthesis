/**
 * The rows of a subagent, under the call that started it
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-BZBG).
 */

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

import { readGraduationLogRows } from "../../api";
import { logDebug } from "../../logging";
import type { GraduationLogCursor, GraduationLogRow } from "../../types";
import type { RowScope } from "./callDetail";
import { mergeRows } from "./pages";

const CHILD_PAGE = 200;
const CHILD_PAGE_MAX = 1000;

interface Held {
  rows: GraduationLogRow[];
  older: GraduationLogCursor | null;
}

export function SubagentRows({
  scope,
  parent,
  protocol,
  onDrawn,
  render,
}: {
  scope: RowScope;
  parent: GraduationLogRow;
  protocol: boolean;
  onDrawn?: () => void;
  render: (row: GraduationLogRow) => ReactNode;
}) {
  const [held, setHeld] = useState<Held | null>(null);
  const [failed, setFailed] = useState(false);
  const heldRef = useRef(held);
  heldRef.current = held;
  // The place of the reader is put right before the change is seen.
  useLayoutEffect(() => {
    if (held) onDrawn?.();
  }, [held, onDrawn]);
  const { runId, phaseId, pass } = scope;
  const passKey = JSON.stringify(pass);
  const { sequence, updatedSequence } = parent;

  const read = useCallback(
    (more: { cursor?: GraduationLogCursor; limit: number }) =>
      readGraduationLogRows({
        runId,
        phaseId,
        pass: JSON.parse(passKey),
        filter: "all",
        protocol,
        parent: sequence,
        ...more,
      }),
    [runId, phaseId, passKey, protocol, sequence],
  );

  // The rows of another reading of the subagent do not stay.
  useEffect(() => setHeld(null), [read]);

  // The call changes with each row of its subagent, so its own newest sequence
  // says when to read. One read runs at a time.
  const reading = useRef<{ read: typeof read; again: boolean } | null>(null);
  useEffect(() => {
    if (reading.current?.read === read) {
      reading.current.again = true;
      return;
    }
    const mine = { read, again: false };
    reading.current = mine;
    const run = () => {
      mine.again = false;
      // What is held is read again, because an entry can change, with room for
      // what was added.
      const limit = Math.min(CHILD_PAGE_MAX, CHILD_PAGE + (heldRef.current?.rows.length ?? 0));
      read({ limit }).then(
        (page) => {
          if (reading.current !== mine) return;
          setFailed(false);
          setHeld((before) => ({
            rows: mergeRows(before?.rows ?? [], page.rows),
            older: before && before.rows.length > 0 ? before.older : (page.olderCursor ?? null),
          }));
          if (mine.again) run();
          else reading.current = null;
        },
        () => {
          if (reading.current !== mine) return;
          reading.current = null;
          logDebug(["frontend"], "the rows of a subagent could not be read", {
            runId,
            phaseId,
            sequence,
          });
          setFailed(true);
        },
      );
    };
    run();
  }, [read, updatedSequence, runId, phaseId, sequence]);

  // An answer that arrives after the call is closed changes nothing.
  useEffect(
    () => () => {
      reading.current = null;
    },
    [],
  );

  const older = held?.older ?? null;
  const reader = useRef(read);
  reader.current = read;
  const [readingEarlier, setReadingEarlier] = useState(false);
  const readEarlier = () => {
    if (!older || readingEarlier) return;
    setReadingEarlier(true);
    read({ cursor: older, limit: CHILD_PAGE_MAX })
      .then(
        (page) => {
          // An answer for another reading of the subagent is not of these rows.
          if (reader.current !== read) return;
          setHeld((before) => ({
            rows: mergeRows(before?.rows ?? [], page.rows, false),
            older: page.olderCursor ?? null,
          }));
        },
        () => {
          if (reader.current === read) setFailed(true);
        },
      )
      .finally(() => setReadingEarlier(false));
  };

  return (
    <div className="glw-children" role="group" aria-label="What the subagent did">
      {failed && (
        <p className="glw-detail__note" role="alert">
          The entries of the subagent could not be read.
        </p>
      )}
      {!held && !failed && (
        <p className="glw-detail__note" role="status">
          Reading the entries…
        </p>
      )}
      {older && (
        <button type="button" className="btn btn--ghost btn--sm" disabled={readingEarlier} onClick={readEarlier}>
          Show the earlier entries
        </button>
      )}
      {held?.rows.map(render)}
    </div>
  );
}
