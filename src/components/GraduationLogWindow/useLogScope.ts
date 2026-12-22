/**
 * What one selected scope of the graduation log window holds, and how it grows
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-LUQI,
 * GLW-FR-QDWA, GLW-FR-RQEV, GLW-FR-NFLN, GLW-FR-DAAN, GLW-FR-ALGO).
 *
 * The window holds no source of truth (GLW-FR-THAX). Every row it shows came
 * back through a read, every read is bounded to one page (GLW-FR-ZPUH), and an
 * answer for a scope the reader has since left is discarded rather than merged
 * (GLW-FR-NFLN).
 */

import { useCallback, useEffect, useRef, useState } from "react";

import { readGraduationLogRows } from "../../api";
import { onGraduationLogRecordsAppended } from "../../events";
import { logDebug, logWarn } from "../../logging";
import { scopeKey, scopeOf, type LogScopeEntry } from "../../state/graduation/logScopes";
import { ACTIVITY_STREAM, answersFor, mergeRows } from "./pages";
import type {
  GraduationLogCursor,
  GraduationLogFailure,
  GraduationLogReadStatus,
  GraduationLogRow,
  GraduationLogRowFilter,
  GraduationLogRowPage,
  GraduationLogSearchResult,
} from "../../types";

/** GLW-FR-ZPUH: one page, never a whole scope. */
export const PAGE_LIMIT = 200;
/** GLW-FR-ALGO: the page of a read that goes back to a place in the log. */
export const REACH_LIMIT = 1000;

export interface LogScopeState {
  /** The selection that these rows are of, or null before the first one. */
  key: string | null;
  rows: GraduationLogRow[];
  /** Changed rows from before the held ones. They join with their own page. */
  ahead: GraduationLogRow[];
  status: GraduationLogReadStatus | null;
  search: GraduationLogSearchResult;
  matchedTotal: number;
  failure: GraduationLogFailure | null;
  olderCursor: GraduationLogCursor | null;
  oldestReached: boolean;
  latestSequence: number;
  /** GLW-FR-NMOD: a read is in flight and nothing is yet held. */
  loading: boolean;
  /** GLW-FR-UZAB: its own indication, and none of the five states. */
  loadingOlder: boolean;
  olderFailed: boolean;
  /** GLW-FR-ALGO: the sequence that reads of older pages go back to. */
  reaching: number | null;
  /** GLW-FR-OJXH: the read failed and the window says so rather than blanking. */
  readError: string | null;
}

const EMPTY: LogScopeState = {
  key: null,
  rows: [],
  ahead: [],
  status: null,
  search: "not_requested",
  matchedTotal: 0,
  failure: null,
  olderCursor: null,
  oldestReached: true,
  latestSequence: 0,
  loading: true,
  loadingOlder: false,
  olderFailed: false,
  reaching: null,
  readError: null,
};

/** GLW-FR-VRTC: whether a page is behind the newest one that was merged. */
const isStale = (held: LogScopeState, page: GraduationLogRowPage): boolean =>
  held.status !== null && page.latestSequence < held.latestSequence;

/** GLW-FR-ALGO: whether the row that began at `sequence` would be held. */
const holds = (state: LogScopeState, sequence: number): boolean =>
  state.oldestReached || (state.rows.length > 0 && state.rows[0].sequence <= sequence);

/** The state after a page that is the newest one, or that follows it. */
function grown(held: LogScopeState, page: GraduationLogRowPage): LogScopeState {
  const stale = isStale(held, page);
  const first = held.rows.length === 0;
  // A changed row from before the held ones waits for its own page. Shown now,
  // it would stand beside rows that it does not follow.
  const fits = (row: GraduationLogRow) =>
    first || held.oldestReached || row.sequence >= held.rows[0].sequence;
  const arriving = page.rows.filter(fits);
  const early = page.rows.filter((row) => !fits(row));
  const next: LogScopeState = {
    ...held,
    rows: mergeRows(held.rows, arriving, !stale),
    ahead: mergeRows(held.ahead, early, !stale),
    olderCursor: first ? (page.olderCursor ?? null) : held.olderCursor,
    // GLW-FR-QDWA: an append never says that the beginning is on screen.
    oldestReached: first ? page.oldestReached : held.oldestReached,
    loading: false,
    readError: null,
  };
  if (stale) return next;
  return {
    ...next,
    status: page.status,
    search: page.search,
    matchedTotal: page.matchedTotal,
    failure: page.failure ?? null,
    latestSequence: page.latestSequence,
  };
}

/** The state after a page from before the held rows. */
function withOlder(held: LogScopeState, page: GraduationLogRowPage): LogScopeState {
  const rows = mergeRows(held.rows, page.rows, !isStale(held, page));
  const from = page.oldestReached ? 0 : (rows[0]?.sequence ?? 0);
  return {
    ...held,
    // GLW-FR-RQEV: a change that arrived before its row is not lost.
    rows: mergeRows(rows, held.ahead.filter((row) => row.sequence >= from)),
    ahead: held.ahead.filter((row) => row.sequence < from),
    olderCursor: page.olderCursor ?? null,
    oldestReached: page.oldestReached,
    loadingOlder: false,
  };
}

export interface LogScopeRequest {
  runId: string;
  phaseId: string;
  entry: LogScopeEntry | null;
  /** GLW-FR-IMKM: applied to the selected scope alone. */
  query: string;
  filter?: GraduationLogRowFilter;
  /** GLW-FR-UAXV: whether the protocol events are shown. */
  protocol?: boolean;
  /** GLW-FR-DAAN: a change of it reads the newest page again. */
  runState?: string;
}

export interface LogScope {
  state: LogScopeState;
  /** The newest page of the present selection was read. */
  ready: boolean;
  /** GLW-FR-QDWA: ask for the page before the oldest row held. */
  loadOlder: () => void;
  /** GLW-FR-ALGO: read older pages until the row of `sequence` is held. */
  reach: (sequence: number) => void;
  /** GLW-FR-OJXH: read the newest page again after a failure. */
  reload: () => void;
}

export function useLogScope(request: LogScopeRequest): LogScope {
  const { runId, phaseId, entry, query, filter = "all", protocol = false, runState } = request;
  const [state, setState] = useState<LogScopeState>(EMPTY);
  const stateRef = useRef(state);
  stateRef.current = state;
  const key = [scopeKey(runId, phaseId, entry), filter, protocol, query].join(" ");
  const keyRef = useRef(key);
  keyRef.current = key;
  // The entry's **key** is what a scope change is decided from, never the
  // object: a reload of the run's listing hands the surface an equal entry in a
  // new object, and re-reading on that would throw away the page and the
  // reader's place in it for no change at all.
  const requestRef = useRef({ runId, phaseId, entry, query, filter, protocol });
  requestRef.current = { runId, phaseId, entry, query, filter, protocol };
  const entryKey = entry?.key ?? null;
  /** GRS-FR-ENAT: the sequence that the next `after` read names. */
  const nextAfter = useRef(0);
  /** GLW-FR-GZWN: at most one newest-page or `after` read runs at a time. */
  const reading = useRef(false);
  const again = useRef<"after" | "newest" | null>(null);
  // GLW-FR-QDWA: at most one older-page request in flight at a time.
  const olderInFlight = useRef(false);
  const [attempt, setAttempt] = useState(0);

  /** One read of the selected scope. It throws for an answer of another one. */
  const readPage = useCallback(
    async (more: { cursor?: GraduationLogCursor; limit?: number }) => {
      const asked = requestRef.current;
      if (!asked.entry) throw new Error("no scope is selected");
      const page = await readGraduationLogRows({
        runId: asked.runId,
        phaseId: asked.phaseId,
        pass: scopeOf(asked.entry),
        cursor: more.cursor,
        limit: more.limit ?? PAGE_LIMIT,
        query: asked.query.trim() === "" ? null : asked.query,
        filter: asked.filter,
        protocol: asked.protocol,
      });
      if (!answersFor(page, asked)) {
        logWarn(["frontend"], "the run log page answered for another scope", {
          runId: asked.runId,
          phaseId: asked.phaseId,
        });
        throw new Error("The log answered for another run, phase, or scope.");
      }
      return page;
    },
    [],
  );

  /**
   * GLW-FR-DAAN: read again every row that is held, one bounded page after the
   * other. A call that a turn left open changes with no record of its own, so
   * no `after` read returns it.
   */
  const readHeldAgain = useCallback(async () => {
    const forKey = keyRef.current;
    const oldest = stateRef.current.rows[0]?.sequence ?? 0;
    let cursor: GraduationLogCursor | undefined;
    do {
      const page: GraduationLogRowPage = await readPage({ cursor, limit: REACH_LIMIT });
      if (keyRef.current !== forKey) return;
      setState((current) => grown(current, page));
      cursor = page.olderCursor ?? undefined;
    } while (cursor && cursor.sequence > oldest);
  }, [readPage]);

  /** GLW-FR-LUQI: the rows that are new or changed. */
  const readAfter = useCallback(async () => {
    const forKey = keyRef.current;
    let more = true;
    while (more) {
      const page = await readPage({
        cursor: {
          runId: requestRef.current.runId,
          stream: ACTIVITY_STREAM,
          direction: "after",
          sequence: nextAfter.current,
        },
      });
      if (keyRef.current !== forKey) return;
      setState((current) => grown(current, page));
      // A full page of changes leaves the later ones for the next read.
      more = page.nextAfter > nextAfter.current && page.nextAfter < page.latestSequence;
      nextAfter.current = Math.max(nextAfter.current, page.nextAfter);
    }
  }, [readPage]);

  /** GLW-FR-GZWN: one of the two reads, or a note that one more is asked for. */
  const follow = useCallback(
    (what: "after" | "newest") => {
      const forKey = keyRef.current;
      if (reading.current) {
        if (again.current !== "newest") again.current = what;
        return;
      }
      reading.current = true;
      // What the held rows say anew does not say that nothing was added since.
      const read = what === "newest" ? readHeldAgain().then(readAfter) : readAfter();
      read
        .catch(() => {
          logDebug(["frontend"], "a run log append could not be read back", { runId, phaseId });
        })
        .finally(() => {
          if (keyRef.current !== forKey) return;
          reading.current = false;
          const waiting = again.current;
          again.current = null;
          if (waiting) follow(waiting);
        });
    },
    [phaseId, readAfter, readHeldAgain, runId],
  );

  // GLW-FR-LUQI: the newest page whenever a scope is selected.
  useEffect(() => {
    reading.current = false;
    again.current = null;
    olderInFlight.current = false;
    nextAfter.current = 0;
    if (!requestRef.current.entry) {
      setState({ ...EMPTY, key, loading: false, status: "empty" });
      return undefined;
    }
    setState({ ...EMPTY, key });
    let cancelled = false;
    reading.current = true;
    readPage({}).then(
      (page) => {
        if (cancelled) return;
        nextAfter.current = page.nextAfter;
        setState((held) => grown(held, page));
        reading.current = false;
        // GLW-FR-GZWN: an append that arrived while this page was in flight.
        const waiting = again.current;
        again.current = null;
        if (waiting) follow(waiting);
      },
      (error: unknown) => {
        if (cancelled) return;
        reading.current = false;
        logWarn(["frontend"], "the run log page could not be read", { runId, phaseId });
        setState({
          ...EMPTY,
          key,
          loading: false,
          readError: error instanceof Error ? error.message : String(error),
        });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [runId, phaseId, entryKey, key, readPage, follow, attempt]);

  // GLW-FR-LUQI: told that this run and stream grew, the window asks for the
  // rows after the newest it holds. It renders nothing from the payload.
  useEffect(() => {
    if (!entryKey) return undefined;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void onGraduationLogRecordsAppended((payload) => {
      if (cancelled || payload.runId !== runId || payload.stream !== ACTIVITY_STREAM) return;
      follow("after");
    }).then((off) => {
      if (cancelled) off();
      else unlisten = off;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [runId, entryKey, follow]);

  // GLW-FR-DAAN: a call whose turn ended has no record that says so.
  const seenState = useRef(runState);
  useEffect(() => {
    if (seenState.current === runState) return;
    seenState.current = runState;
    if (requestRef.current.entry) follow("newest");
  }, [runState, follow]);

  const readOlder = useCallback(
    (limit: number) => {
      const forKey = keyRef.current;
      const { olderCursor, oldestReached } = stateRef.current;
      if (olderInFlight.current || !olderCursor || oldestReached) return;
      olderInFlight.current = true;
      setState((held) => ({ ...held, loadingOlder: true, olderFailed: false }));
      readPage({ cursor: olderCursor, limit }).then(
        (page) => {
          // GLW-FR-NFLN: an answer for a scope the reader has left does not
          // release the guard that the scope they are on now holds.
          if (keyRef.current !== forKey) return;
          olderInFlight.current = false;
          setState((held) => withOlder(held, page));
        },
        () => {
          if (keyRef.current !== forKey) return;
          olderInFlight.current = false;
          // GLW-FR-UZAB: what is held stays on screen, and the window offers to
          // ask again rather than emptying itself.
          setState((held) => ({
            ...held,
            loadingOlder: false,
            olderFailed: true,
            reaching: null,
          }));
        },
      );
    },
    [readPage],
  );

  const loadOlder = useCallback(() => readOlder(PAGE_LIMIT), [readOlder]);

  const reach = useCallback((sequence: number) => {
    setState((held) => ({
      ...held,
      reaching: holds(held, sequence) ? null : Math.min(sequence, held.reaching ?? sequence),
    }));
  }, []);

  // GLW-FR-ALGO: one bounded page after the other, until the row is held.
  const { reaching, loadingOlder } = state;
  useEffect(() => {
    if (reaching === null || loadingOlder) return;
    if (holds(state, reaching)) setState((held) => ({ ...held, reaching: null }));
    else readOlder(REACH_LIMIT);
  }, [state, reaching, loadingOlder, readOlder]);

  const reload = useCallback(() => setAttempt((at) => at + 1), []);

  return { state, ready: state.key === key && !state.loading, loadOlder, reach, reload };
}
