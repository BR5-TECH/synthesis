/**
 * The milestone list of the selected run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-WQHM,
 * GRU-FR-NKDU, GRU-FR-CYDK, GRU-FR-JHVX, GRU-FR-ZCTP, GRU-FR-PZGA,
 * GRU-FR-PCRJ, GRU-FR-VZTD, GRU-FR-FSOL, GRU-FR-PAQZ, GRU-FR-LMTX).
 *
 * It shows the newest milestone snapshot of the run's current turn, read from
 * the run's persisted activity stream. The snapshot is the whole list the
 * agent last gave, so one record is the whole read. It reads no observability
 * record and no `message` summary.
 */

import { useEffect, useMemo, useState } from "react";

import { readGraduationLogs } from "../../api/streams";
import {
  MILESTONE_KIND,
  foldedCount,
  isPrSummaryRun,
  milestoneStateLabel,
  milestonesFromSnapshot,
  minutesLabel,
  turnHasEnded,
} from "../../state/graduation";
import type { Milestone, MilestoneView } from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { TurnReadUnavailable, useTurnRead } from "./useTurnRead";

/** The newest `milestone` record of a turn: its summary and its time. */
export interface NewestMilestone {
  summary: string;
  atMs: number | null;
  sequence: number | null;
}

/**
 * GRU-FR-JHVX: the newest `milestone` record of one turn, or null where the
 * turn holds none.
 */
export async function readNewestMilestone(
  runId: string,
  phaseId: string,
  pass: number,
): Promise<NewestMilestone | null> {
  const page = await readGraduationLogs({
    runId,
    phaseId,
    pass: { kind: "pass", pass },
    stream: "activity",
    cursor: null,
    limit: 1,
    kinds: [MILESTONE_KIND],
  });
  // GRU-FR-ELDK: a page that says the stream could not be read is a failed
  // read, so the list stays as it was rather than going empty.
  if (page.status === "unavailable" || page.status === "persistence_failed") {
    throw new TurnReadUnavailable(page.status);
  }
  const record = page.entries[page.entries.length - 1]?.record as
    | { summary?: unknown; at?: unknown; sequence?: unknown }
    | undefined;
  if (typeof record?.summary !== "string") return null;
  const at = typeof record.at === "string" ? Date.parse(record.at) : Number.NaN;
  return {
    summary: record.summary,
    atMs: Number.isNaN(at) ? null : at,
    sequence: typeof record.sequence === "number" ? record.sequence : null,
  };
}

function sameRecord(a: NewestMilestone | null, b: NewestMilestone | null): boolean {
  return a?.summary === b?.summary && a?.atMs === b?.atMs;
}

/**
 * GRU-FR-FSOL: a render once a minute while `running`. The time itself is read
 * at each render, so a new snapshot shows current times too.
 */
function useMinuteTick(running: boolean): void {
  const [, setTick] = useState(0);
  useEffect(() => {
    if (!running) return undefined;
    const timer = window.setInterval(() => setTick((tick) => tick + 1), 60_000);
    return () => window.clearInterval(timer);
  }, [running]);
}

function MilestoneRow({ milestone, nowMs }: { milestone: Milestone; nowMs: number | null }) {
  return (
    <li
      className="graduation__milestone"
      data-state={milestone.state}
      data-testid="graduation-milestone"
    >
      {/* GRU-FR-CYDK: the state in words, not by mark or colour alone. */}
      <span className="graduation__milestone-state">{milestoneStateLabel(milestone.state)}</span>
      {/* GRU-FR-LMTX: a model wrote the title, so it is plain text. */}
      <span className="graduation__milestone-title">{milestone.title}</span>
      {/* GRU-FR-PCRJ: how long an active milestone has been active. */}
      {milestone.state === "active" && nowMs !== null && milestone.sinceMs !== null ? (
        <span className="graduation__milestone-time" data-testid="graduation-milestone-time">
          {minutesLabel(milestone.sinceMs, nowMs)}
        </span>
      ) : null}
    </li>
  );
}

/** GRU-FR-VZTD: the time since the newest record, in words. */
function freshness(atMs: number, nowMs: number): string {
  const span = minutesLabel(atMs, nowMs);
  return span === "under 1 min" ? "updated just now" : `updated ${span} ago`;
}

export function MilestoneList({ run }: { run: GraduationRun }) {
  // GRU-FR-JHVX / GRU-FR-ZCTP: the newest snapshot of the run's current turn.
  const newest = useTurnRead(run, readNewestMilestone, sameRecord, "milestones");
  const ended = turnHasEnded(run);
  const view = useMemo(
    () => (newest ? milestonesFromSnapshot(newest.summary, ended) : null),
    [newest, ended],
  );
  // GRU-FR-ELDK: a summary that is no snapshot leaves the list as it was,
  // with the time of the record that gave it.
  const [held, setHeld] = useState<{ view: MilestoneView; atMs: number | null } | null>(null);
  useEffect(() => {
    const atMs = newest?.atMs ?? null;
    if (view !== null) {
      setHeld((prev) => (prev?.view === view && prev.atMs === atMs ? prev : { view, atMs }));
    } else if (newest === null) setHeld(null);
  }, [view, newest]);
  const shown = held?.view ?? null;
  const [expanded, setExpanded] = useState(false);
  useMinuteTick(!ended && shown !== null);
  const nowMs = Date.now();

  // GRU-FR-NKDU: a PR summary run and a turn with no list render nothing.
  if (isPrSummaryRun(run) || shown === null) return null;
  const milestones = shown.milestones;
  const done = milestones.filter((m) => m.state === "done").length;
  const folded = foldedCount(milestones);
  const visible = expanded ? milestones : milestones.slice(folded);
  // GRU-FR-PAQZ: the row says "done or skipped" where one folded milestone is skipped.
  const anySkipped = milestones.slice(0, folded).some((m) => m.state === "skipped");
  const foldLabel = `${folded} ${anySkipped ? "done or skipped" : "done"}`;
  const liveNow = ended ? null : nowMs;
  return (
    <section
      className="graduation__milestones"
      aria-label="Milestones"
      data-testid="graduation-milestones"
    >
      <div className="graduation__milestones-top">
        <h4 className="graduation__milestones-head t-eyebrow">Milestones</h4>
        {/* GRU-FR-VZTD: the count, and while the turn works, the freshness. */}
        <span className="graduation__milestones-meta" data-testid="graduation-milestones-meta">
          {`${done} of ${milestones.length} done`}
          {liveNow !== null && held?.atMs != null ? `, ${freshness(held.atMs, liveNow)}` : ""}
        </span>
      </div>
      {folded > 0 ? (
        // GRU-FR-PAQZ: the leading done and skipped milestones of a long list.
        <button
          type="button"
          className="graduation__milestones-fold"
          aria-expanded={expanded}
          data-testid="graduation-milestones-fold"
          onClick={() => setExpanded((open) => !open)}
        >
          {expanded ? `Hide ${foldLabel}` : foldLabel}
        </button>
      ) : null}
      <ol className="graduation__milestones-rows">
        {visible.map((milestone, at) => (
          <MilestoneRow key={at} milestone={milestone} nowMs={liveNow} />
        ))}
      </ol>
    </section>
  );
}
