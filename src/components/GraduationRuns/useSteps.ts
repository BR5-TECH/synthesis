/**
 * What the run timeline reads from a run's activity stream: the steps of its
 * turns (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-OWMG,
 * RTL-FR-WLNG, RTL-FR-MMTM, RTL-FR-COWN, RTL-FR-QAMA).
 *
 * One record is a whole state of the milestone tool, so one record is the whole
 * read of a turn.
 */

import { useCallback, useEffect, useRef, useState } from "react";

import { readGraduationLogs } from "../../api/streams";
import { logDebug } from "../../logging";
import { MILESTONE_KIND, stepsFromSnapshot } from "../../state/graduation";
import type { TurnRef, TurnSteps } from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { TurnReadUnavailable, useTurnRead } from "./useTurnRead";

/** The newest steps of a turn, and when the agent gave them. */
export interface ReadSteps {
  steps: TurnSteps;
  atMs: number | null;
  sequence: number | null;
}

/** The newest `limit` milestone records of one turn, the oldest first. */
async function readSnapshots(runId: string, turn: TurnRef, limit: number) {
  const page = await readGraduationLogs({
    runId,
    phaseId: turn.phaseId,
    pass: { kind: "pass", pass: turn.pass },
    stream: "activity",
    cursor: null,
    limit,
    kinds: [MILESTONE_KIND],
  });
  // RTL-FR-COWN: a page that says the stream could not be read is a failed
  // read, so the view stays as it was rather than going empty.
  if (page.status === "unavailable" || page.status === "persistence_failed") {
    throw new TurnReadUnavailable(page.status);
  }
  return page.entries.map(
    (entry) => entry.record as { summary?: unknown; at?: unknown; sequence?: unknown },
  );
}

/**
 * RTL-FR-OWMG: the newest steps of one turn, or null where it gave none. A
 * summary that is no snapshot is a failed read, so what is shown stays.
 */
export async function readNewestSteps(
  runId: string,
  phaseId: string,
  pass: number,
): Promise<ReadSteps | null> {
  const records = await readSnapshots(runId, { phaseId, pass } as TurnRef, 1);
  const record = records[records.length - 1];
  if (!record) return null;
  const steps = typeof record.summary === "string" ? stepsFromSnapshot(record.summary) : null;
  if (!steps) throw new TurnReadUnavailable("no_snapshot");
  const at = typeof record.at === "string" ? Date.parse(record.at) : Number.NaN;
  return {
    steps,
    atMs: Number.isNaN(at) ? null : at,
    sequence: typeof record.sequence === "number" ? record.sequence : null,
  };
}

function sameSteps(a: ReadSteps | null, b: ReadSteps | null): boolean {
  if (a === null || b === null) return a === b;
  return a.sequence !== null && a.sequence === b.sequence;
}

/** RTL-FR-OWMG: the newest steps of `turn`, kept fresh while it works. */
export function useSteps(run: GraduationRun, turn: TurnRef | null): ReadSteps | null {
  return useTurnRead(run, readNewestSteps, sameSteps, "steps", turn);
}

/** RTL-FR-EUKG: what made the newest revision, and the steps before it. */
export interface Revision {
  planChange: string | null;
  /** Null where no snapshot of an earlier revision was read. */
  before: TurnSteps | null;
}

/** RTL-FR-MMTM: how many snapshots the comparison reads. */
export const REVISION_PAGE = 20;

/**
 * RTL-FR-WLNG, RTL-FR-MMTM: the revision that `newest` belongs to. It is read
 * once for each revision above 1. A read that fails gives no marks.
 */
export function useRevision(
  runId: string,
  turn: TurnRef | null,
  newest: TurnSteps | null,
): Revision | null {
  const revision = newest?.revision ?? 0;
  const phaseId = turn?.phaseId ?? null;
  const pass = turn?.pass ?? null;
  const key = `${runId}|${phaseId}|${pass}|${revision}`;
  const [held, setHeld] = useState<{ key: string; value: Revision } | null>(null);
  useEffect(() => {
    if (revision < 2 || phaseId === null || pass === null) return undefined;
    let cancelled = false;
    readSnapshots(runId, { phaseId, pass }, REVISION_PAGE)
      .then((records) => {
        if (cancelled) return;
        const read = records
          .map((record) =>
            typeof record.summary === "string" ? stepsFromSnapshot(record.summary) : null,
          )
          .filter((steps): steps is TurnSteps => steps !== null)
          .reverse();
        setHeld({
          key,
          value: {
            // The snapshot that raised the revision holds the reason. The next
            // one of the same revision holds none (MLT-FR-QJWS).
            planChange:
              read.find((steps) => steps.revision === revision && steps.planChange)?.planChange ??
              null,
            before: read.find((steps) => steps.revision < revision) ?? null,
          },
        });
      })
      .catch(() => {
        logDebug(["frontend"], "the revisions of a run's steps could not be read", {
          runId,
          phaseId,
          pass,
        });
      });
    return () => {
      cancelled = true;
    };
  }, [runId, phaseId, pass, revision, key]);
  return held && held.key === key ? held.value : null;
}

/**
 * RTL-FR-WLNG: the steps of the earlier passes that the author opened. Each is
 * read once and kept while the run stays selected. A read that fails is tried
 * again when the author opens the pass again.
 */
export function usePastSteps(runId: string): {
  past: ReadonlyMap<number, ReadSteps | null>;
  load: (pass: number) => void;
} {
  const [past, setPast] = useState<ReadonlyMap<number, ReadSteps | null>>(() => new Map());
  const asked = useRef(new Set<number>());
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const load = useCallback(
    (pass: number) => {
      if (asked.current.has(pass)) return;
      asked.current.add(pass);
      readNewestSteps(runId, "working", pass)
        .then((read) => {
          if (alive.current) setPast((held) => new Map(held).set(pass, read));
        })
        .catch(() => {
          asked.current.delete(pass);
          logDebug(["frontend"], "the steps of an earlier pass could not be read", {
            runId,
            phaseId: "working",
            pass,
          });
        });
    },
    [runId],
  );
  return { past, load };
}

/** RTL-FR-QAMA: the time, which advances once a minute while `active`. */
export function useMinuteTick(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return undefined;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 60_000);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}
