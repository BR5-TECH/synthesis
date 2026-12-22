/**
 * The shared set-up of the run timeline tests
 * (`../components/GraduationRuns/timeline*.test.tsx` and their siblings).
 *
 * Each test file mocks `@tauri-apps/api/core` and `@tauri-apps/api/event` with
 * `vi.fn()` and calls `resetTimelineBackend()` in `beforeEach`. A test puts the
 * snapshots that a turn holds with `put`, and `append` tells the timeline that
 * the stream of a run grew.
 */
import { act, render } from "@testing-library/react";
import { vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { RunTimeline, type RunTimelineProps } from "../components/GraduationRuns/runTimeline";
import { GRADUATION_LOG_RECORDS_APPENDED } from "../events";
import { resetLogBufferForTest } from "../logging";
import type { TurnSteps } from "../state/graduation";
import type { GraduationLogPage, GraduationRun } from "../types";
import { makeActivityEntry, makeLogPage } from "./graduationFixtures";
import { snapshotOf } from "./timelineFixtures";

export const invoked = vi.mocked(invoke);
export const listened = vi.mocked(listen);

type Phase = "working" | "review";

export interface LogRead {
  runId: string;
  phaseId: string;
  pass: { kind: string; pass: number };
  stream: string;
  limit: number;
  kinds: string[];
}

interface Held {
  kind: string;
  summary: string;
  at: string;
}

const records = new Map<string, Held[]>();
/** Answers a read in place of the records, where it gives a page or a promise. */
let answer: ((read: LogRead) => Promise<GraduationLogPage> | undefined) | null = null;

/** Sets what answers the reads until the next reset. Null gives the records back. */
export function answerWith(next: typeof answer): void {
  answer = next;
}

/** Adds one record to the turn of `runId` in `phase` and `pass`. */
export function put(
  runId: string,
  phase: Phase,
  pass: number,
  held: TurnSteps | string,
  { kind = "milestone", at = "2026-09-06T09:04:00Z" }: { kind?: string; at?: string } = {},
): void {
  const key = `${runId}|${phase}|${pass}`;
  const list = records.get(key) ?? [];
  list.push({ kind, at, summary: typeof held === "string" ? held : snapshotOf(held) });
  records.set(key, list);
}

/** The page that the backend answers for one read. */
export function pageOf(read: LogRead): GraduationLogPage {
  const all = records.get(`${read.runId}|${read.phaseId}|${read.pass.pass}`) ?? [];
  const entries = all
    .map((held, at) => makeActivityEntry(at + 1, held.summary, { kind: held.kind, at: held.at }))
    .filter((entry) => read.kinds.includes(String(entry.record.kind)))
    .slice(-read.limit);
  return makeLogPage({ status: entries.length > 0 ? "available" : "empty", entries });
}

export function resetTimelineBackend(): void {
  records.clear();
  answer = null;
  resetLogBufferForTest();
  invoked.mockReset();
  invoked.mockImplementation(async (command: string, args) => {
    if (command === "append_log_records") return undefined;
    if (command !== "read_graduation_logs") throw new Error(`unexpected command ${command}`);
    const read = args as unknown as LogRead;
    return (await answer?.(read)) ?? pageOf(read);
  });
  listened.mockReset();
  listened.mockImplementation(async () => () => {});
}

/** The reads of the milestone records alone, in order. */
export function stepReads(): LogRead[] {
  return invoked.mock.calls
    .filter(([command]) => command === "read_graduation_logs")
    .map(([, args]) => args as unknown as LogRead)
    .filter((read) => read.kinds.length === 1 && read.kinds[0] === "milestone");
}

/** Tells every listener that a stream of `runId` grew, and settles the reads. */
export async function append(runId: string, stream = "activity"): Promise<void> {
  const handlers = listened.mock.calls
    .filter(([name]) => name === GRADUATION_LOG_RECORDS_APPENDED)
    .map(([, handler]) => handler as (event: unknown) => void);
  await act(async () => {
    for (const handler of handlers) handler({ payload: { runId, stream, latestSequence: 9 } });
  });
}

export function timelineOf(run: GraduationRun, over: Partial<RunTimelineProps> = {}) {
  return (
    <RunTimeline
      key={run.id}
      run={run}
      onActivateStage={() => {}}
      proof={null}
      end={null}
      {...over}
    />
  );
}

/** Renders the timeline of a run and settles its first reads. */
export async function show(run: GraduationRun, over: Partial<RunTimelineProps> = {}) {
  const view = render(timelineOf(run, over));
  await act(async () => {});
  return {
    ...view,
    async change(next: GraduationRun, with_: Partial<RunTimelineProps> = over) {
      view.rerender(timelineOf(next, with_));
      await act(async () => {});
    },
  };
}
