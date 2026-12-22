/**
 * One page of one of a run's two log streams, `activity` and `structured`
 * (`../../specifications/core/GRS-graduation-run-log-storage.md`).
 *
 * The window reads these and holds no source of truth of its own
 * (`../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-THAX). A
 * record is returned exactly as the file holds it, so its own fields are the
 * persisted ones and stay in the shape the backend wrote (GRS-FR-HVUJ).
 */

import type { GraduationLogFailure } from "./graduation";

/** GLW-FR-FPUX: the window reads `activity`; `structured` is the observability file. */
export type GraduationLogStream = "activity" | "structured";

/** GRS contract surface: what a read's pass scope names. */
export type GraduationLogPassScope =
  | { kind: "pass"; pass: number }
  | { kind: "run_level" }
  | { kind: "phase" };

/** GRS-FR-UEIL: valid only for the run and the stream it names. */
export interface GraduationLogCursor {
  runId: string;
  stream: GraduationLogStream;
  direction: "after" | "before";
  sequence: number;
}

/** GRS-FR-HVUJ: computed for one read, and written to neither file. */
export interface GraduationLogPresentation {
  /** True exactly where the persisted `pass` is null. */
  runLevel: boolean;
}

/** GRS-FR-DYPS: the persisted record beside what the read computed about it. */
export interface GraduationLogPageEntry {
  record: Record<string, unknown>;
  presentation: GraduationLogPresentation;
}

/** GRS-FR-CTQI: exactly one of four. */
export type GraduationLogReadStatus =
  | "available"
  | "empty"
  | "unavailable"
  | "persistence_failed";

/** GRS-FR-NSGX: what a query did, beside the status the scope settles. */
export type GraduationLogSearchResult =
  | "not_requested"
  | "matched"
  | "search_no_match";

/** GRS-FR-DYPS: the whole of what one read answers with. */
export interface GraduationLogPage {
  runId: string;
  stream: GraduationLogStream;
  phaseId: string;
  scope: GraduationLogPassScope;
  /** Ascending by the record's own `sequence`, whichever cursor produced them. */
  entries: GraduationLogPageEntry[];
  nextCursor?: GraduationLogCursor | null;
  /** GRS-FR-OWDT: null exactly where `oldestReached` is true. */
  olderCursor?: GraduationLogCursor | null;
  matchedTotal: number;
  oldestReached: boolean;
  latestSequence: number;
  status: GraduationLogReadStatus;
  search: GraduationLogSearchResult;
  failure?: GraduationLogFailure | null;
}

/** GRS-FR-UCZL: records became durable. It carries no record content. */
export interface GraduationLogAppendedPayload {
  runId: string;
  stream: GraduationLogStream;
  latestSequence: number;
}

/** GRS contract surface: which rows a read keeps. */
export type GraduationLogRowFilter = "all" | "messages" | "calls" | "problems";

/** GRS contract surface: how a call of a row stands. */
export type GraduationCallOutcome =
  | "running"
  | "ok"
  | "finished"
  | "failed"
  | "stopped"
  | "no_result";

/** GRS contract surface: the call of a row. */
export interface GraduationLogRowCall {
  tool: string;
  title?: string | null;
  target?: string | null;
  outcome: GraduationCallOutcome;
  exitCode?: number | null;
  added?: number | null;
  removed?: number | null;
  endedAt?: string | null;
  /** The rows of its subagent. */
  childCount: number;
  detail: "kept" | "not_kept" | "none";
}

/** GRS-FR-DZFW: one message, call or event of a scope. */
export interface GraduationLogRow {
  /** Of the record that began the row. It is the identity of the row. */
  sequence: number;
  /** Of the newest record that changed it. */
  updatedSequence: number;
  at: string;
  type: "message" | "call" | "event" | "protocol";
  kind: string;
  text: string;
  /** GRS-FR-UAXV: the title of the step that owns it. */
  step?: string | null;
  /** GRS-FR-BZBG: the call it belongs to. */
  parent?: { sequence: number; label: string } | null;
  call?: GraduationLogRowCall | null;
}

/** GRS contract surface: one page of rows. */
export interface GraduationLogRowPage {
  runId: string;
  phaseId: string;
  scope: GraduationLogPassScope;
  /** Ascending by `sequence`. */
  rows: GraduationLogRow[];
  olderCursor?: GraduationLogCursor | null;
  matchedTotal: number;
  /** GRS-FR-ENAT: the sequence that the next `after` read names. */
  nextAfter: number;
  oldestReached: boolean;
  latestSequence: number;
  status: GraduationLogReadStatus;
  search: GraduationLogSearchResult;
  failure?: GraduationLogFailure | null;
}

/** GRS contract surface: one step of an outline. */
export interface GraduationLogStep {
  /** Null for the rows from before the first step. */
  title?: string | null;
  status: "pending" | "in_progress" | "done" | "skipped" | "dropped";
  callCount: number;
  durationMs: number;
  activeSince?: string | null;
  firstSequence?: number | null;
}

/** GRS contract surface: one call of an outline. */
export interface GraduationLogSpan {
  sequence: number;
  step?: string | null;
  tool: string;
  title?: string | null;
  target?: string | null;
  outcome: GraduationCallOutcome;
  exitCode?: number | null;
  startedAt: string;
  endedAt?: string | null;
}

/** GRS-FR-MOSR: the outline of a whole scope. */
export interface GraduationLogOutline {
  runId: string;
  phaseId: string;
  scope: GraduationLogPassScope;
  startedAt?: string | null;
  endedAt?: string | null;
  steps: GraduationLogStep[];
  spans: GraduationLogSpan[];
  protocolCount: number;
  /** GRS-FR-CVXF: a turn of the scope goes on. */
  live: boolean;
  latestSequence: number;
  status: GraduationLogReadStatus;
  failure?: GraduationLogFailure | null;
}

/** GRS contract surface: a text of a detail, and whether its middle is left out. */
export interface GraduationCutText {
  text: string;
  cut: boolean;
}

/** GRS contract surface: the patch of an edit. */
export interface GraduationCallPatch {
  lines: Array<{
    kind: "hunk" | "context" | "add" | "del";
    old?: number | null;
    new?: number | null;
    text: string;
  }>;
  cut: boolean;
}

/** GRS-FR-XLMB: the detail of one call. */
export interface GraduationCallDetail {
  sequence: number;
  state: "kept" | "not_kept" | "none";
  input?: GraduationCutText | null;
  output?: GraduationCutText | null;
  patch?: GraduationCallPatch | null;
}
