/**
 * What the log window works out from the rows and the outline of a scope
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-TWLF,
 * GLW-FR-YFXO, GLW-FR-NBJD, GLW-FR-CKGK, GLW-FR-HSFF).
 *
 * Pure. Nothing here joins a call to its result or adds up a total: the backend
 * answers both (GLW-FR-HGXL).
 */

import type {
  GraduationLogOutline,
  GraduationLogRow,
  GraduationLogRowCall,
  GraduationLogSpan,
  GraduationLogStep,
} from "../../types";
import { stepState, stepStateLabel } from "./snapshot";

/** A span of time as a call shows it: `<1s`, `3s`, `1m 50s`, `1h 05m`. */
export function durationLabel(ms: number): string {
  const seconds = Math.floor(Math.max(0, ms) / 1000);
  if (seconds < 1) return "<1s";
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) {
    const rest = seconds % 60;
    return rest === 0 ? `${minutes}m` : `${minutes}m ${rest}s`;
  }
  return `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, "0")}m`;
}

/** The same in one unit where there is little room: `40s`, `37m`, `1h 05m`. */
export function shortDurationLabel(ms: number): string {
  return ms < 60_000 || ms >= 3_600_000
    ? durationLabel(ms)
    : `${Math.floor(ms / 60_000)}m`;
}

/** The milliseconds between two instants, or null where one does not read. */
export function millisBetween(from: string, to: string): number | null {
  const span = Date.parse(to) - Date.parse(from);
  return Number.isNaN(span) ? null : Math.max(0, span);
}

/** GLW-FR-TWLF: the outcome of a call, in words. */
export function outcomeWords(call: Pick<GraduationLogRowCall, "outcome" | "exitCode">): string {
  switch (call.outcome) {
    case "failed":
      return typeof call.exitCode === "number" ? `exit ${call.exitCode}` : "failed";
    case "no_result":
      return "no result";
    default:
      return call.outcome;
  }
}

/** GLW-FR-TWLF: whether the row shows the lines of an edit in place of a word. */
export function showsLines(call: GraduationLogRowCall): boolean {
  return call.outcome === "ok" && typeof call.added === "number" && typeof call.removed === "number";
}

/** GLW-FR-ENAT: the title of the group of the rows before the first step. */
export const BEFORE_FIRST_STEP = "Before the first step";

/** One group of the log: a step and those of its rows that are held. */
export interface LogGroup {
  /** The title of the step, or an empty text for the rows before the first. */
  key: string;
  title: string;
  step: GraduationLogStep;
  rows: GraduationLogRow[];
}

export const stepKey = (title: string | null | undefined): string => title ?? "";

/** GLW-FR-YFXO: the state of a step in words, or an empty text for none. */
export function stepWords(step: GraduationLogStep, live: boolean): string {
  if (stepKey(step.title) === "") return "";
  return step.status === "dropped" ? step.status : stepStateLabel(stepState(step.status, live));
}

/**
 * GLW-FR-YFXO, GLW-FR-ENAT: the groups of the held rows, or null where the
 * agent gave no plan and the rows stand with no group.
 *
 * A row can name a step that the outline does not hold yet, because the two are
 * read apart. It then has a group of its own at the end.
 */
export function groupRows(
  rows: readonly GraduationLogRow[],
  outline: GraduationLogOutline | null,
): LogGroup[] | null {
  if (!outline || outline.steps.length === 0) return null;
  const groups = new Map<string, LogGroup>();
  const add = (step: GraduationLogStep) => {
    const key = stepKey(step.title);
    const group = { key, title: key === "" ? BEFORE_FIRST_STEP : key, step, rows: [] };
    groups.set(key, group);
    return group;
  };
  for (const step of outline.steps) add(step);
  for (const row of rows) {
    const key = stepKey(row.step);
    const group =
      groups.get(key) ??
      add({ title: row.step ?? null, status: "in_progress", callCount: 0, durationMs: 0, firstSequence: row.sequence });
    group.rows.push(row);
  }
  return [...groups.values()];
}

/** GLW-FR-YFXO: whether a step holds a row, so that its group can open. */
export const holdsRows = (group: LogGroup): boolean =>
  group.rows.length > 0 || typeof group.step.firstSequence === "number";

/**
 * GLW-FR-NBJD: the step that is open by itself: the active one that started
 * last, else the last one. Only a step that holds a row can be open.
 */
export function openingStep(outline: GraduationLogOutline | null): string | null {
  const steps = outline?.steps ?? [];
  const active = steps
    .filter((step) => step.activeSince && typeof step.firstSequence === "number")
    .sort((a, b) => Date.parse(a.activeSince as string) - Date.parse(b.activeSince as string));
  const last = steps.filter((step) => typeof step.firstSequence === "number");
  const step = active[active.length - 1] ?? last[last.length - 1];
  return step ? stepKey(step.title) : null;
}

/** GLW-FR-CKGK: the narrowest block of the strip. */
export const BLOCK_MIN_PX = 4;

/** One block of the time strip. */
export interface StripBlock {
  /** The calls that share it, in the order in which they began. */
  spans: GraduationLogSpan[];
  /** The worst outcome of its calls. */
  outcome: GraduationLogSpan["outcome"];
  leftPx: number;
  widthPx: number;
  /** How long its calls had the time of the pass. */
  ownMs: number;
}

const BADNESS: Record<GraduationLogSpan["outcome"], number> = {
  failed: 5,
  no_result: 4,
  stopped: 3,
  running: 2,
  finished: 1,
  ok: 0,
};

interface Segment {
  span: GraduationLogSpan;
  from: number;
  to: number;
}

/**
 * GLW-FR-CKGK: which call each instant belongs to: the one that started last of
 * those that run. A call in the background so keeps the time in which nothing
 * else ran.
 */
function segmentsOf(spans: readonly GraduationLogSpan[], nowMs: number): Segment[] {
  const calls = spans
    .map((span) => {
      const from = Date.parse(span.startedAt);
      const end = span.outcome === "running" ? nowMs : Date.parse(span.endedAt ?? "");
      return { span, from, to: Number.isNaN(end) ? from : Math.max(from, end) };
    })
    .filter((call) => !Number.isNaN(call.from))
    .sort((a, b) => a.from - b.from || a.span.sequence - b.span.sequence);
  const out: Segment[] = [];
  const open: Segment[] = [];
  let at = 0;
  /** Give the time up to `until` to the calls that run. */
  const spend = (until: number) => {
    while (open.length > 0) {
      const owner = open[open.length - 1];
      const to = Math.min(owner.to, until);
      if (to > at) {
        out.push({ span: owner.span, from: at, to });
        at = to;
      }
      if (owner.to > until) return;
      open.pop();
    }
  };
  for (const call of calls) {
    spend(call.from);
    at = call.from;
    // A call that took no time has its place, and owns none.
    if (call.to === call.from) out.push(call);
    else open.push(call);
  }
  spend(Number.POSITIVE_INFINITY);
  return out;
}

/** GLW-FR-CKGK: the blocks of the strip, from left to right. */
export function stripBlocks(
  outline: GraduationLogOutline | null,
  nowMs: number,
  widthPx: number,
): StripBlock[] {
  const start = Date.parse(outline?.startedAt ?? "");
  if (!outline || Number.isNaN(start) || widthPx <= BLOCK_MIN_PX) return [];
  const end = Math.max(outline.live ? nowMs : 0, Date.parse(outline.endedAt ?? "") || 0, start + 1);
  const px = (at: number) => ((at - start) / (end - start)) * widthPx;
  const blocks: StripBlock[] = [];
  for (const segment of segmentsOf(outline.spans, nowMs)) {
    const last = blocks[blocks.length - 1];
    const edge = last ? last.leftPx + last.widthPx : 0;
    const left = Math.min(px(segment.from), widthPx - BLOCK_MIN_PX);
    const right = Math.max(px(segment.to), left + BLOCK_MIN_PX);
    // A wide call beside a short one gives way a little. Two short ones share.
    const own = Math.max(left, edge);
    if (last && left < edge && right - own < BLOCK_MIN_PX) {
      if (!last.spans.includes(segment.span)) last.spans.push(segment.span);
      last.widthPx = Math.max(edge, right) - last.leftPx;
      last.ownMs += segment.to - segment.from;
      if (BADNESS[segment.span.outcome] > BADNESS[last.outcome]) last.outcome = segment.span.outcome;
      continue;
    }
    blocks.push({
      spans: [segment.span],
      outcome: segment.span.outcome,
      leftPx: own,
      widthPx: right - own,
      ownMs: segment.to - segment.from,
    });
  }
  return blocks;
}

/** GLW-FR-YFXO, GLW-FR-SIFJ: how long a step that is not active was, or null. */
export function stepTook(step: GraduationLogStep): number | null {
  // A step that was never active has no time, and a skipped one shows none.
  if (step.activeSince || step.status === "skipped" || step.durationMs === 0) return null;
  return step.durationMs;
}

/** What a call is called where there is one text for it. */
export function spanLabel(span: Pick<GraduationLogSpan, "title" | "target" | "tool">): string {
  return span.title || span.target || span.tool;
}

/**
 * GLW-FR-HSFF: the name of a block, in words. The time of a call that runs is no
 * part of it, or a screen reader would hear the name change each second.
 */
export function blockName(block: StripBlock): string {
  const took = (span: GraduationLogSpan) => {
    const ms = span.endedAt ? millisBetween(span.startedAt, span.endedAt) : null;
    return ms === null ? "" : `, ${durationLabel(ms)}`;
  };
  if (block.spans.length === 1) {
    const [span] = block.spans;
    return `${spanLabel(span)}, ${outcomeWords(span)}${took(span)}`;
  }
  const failed = block.spans.filter((span) => BADNESS[span.outcome] >= BADNESS.stopped).length;
  const bad = failed > 0 ? `, ${failed} with a problem` : "";
  const runs = block.spans.some((span) => span.outcome === "running");
  return `${block.spans.length} calls${bad}${runs ? "" : `, ${durationLabel(block.ownMs)}`}`;
}

/**
 * One stable key for each block. A call in the background can have several, and
 * the place of a block changes each second while a turn goes on.
 */
export function blockKeys(blocks: readonly StripBlock[]): string[] {
  const seen = new Map<number, number>();
  return blocks.map(({ spans }) => {
    const { sequence } = spans[0];
    const nth = seen.get(sequence) ?? 0;
    seen.set(sequence, nth + 1);
    return `${sequence}-${nth}`;
  });
}

/** GLW-FR-HSFF: the call that a block opens: its worst one. */
export function blockCall(block: StripBlock): GraduationLogSpan {
  return block.spans.find((span) => span.outcome === block.outcome) ?? block.spans[0];
}

// Colour and cursor sequences of a terminal, which a command can write.
// eslint-disable-next-line no-control-regex
const TERMINAL_SEQUENCE = /\u001b(?:\[[0-?]*[ -/]*[@-~]|\][^\u0007\u001b]*(?:\u0007|\u001b\\)?)/g;

/** An output as text, without the sequences that only a terminal reads. */
export const plainOutput = (text: string): string => text.replace(TERMINAL_SEQUENCE, "");
