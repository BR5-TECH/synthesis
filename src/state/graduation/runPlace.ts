/**
 * Where a run worked, and what the author can start there
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-GDUL to
 * GRU-FR-ZXHV, `../../../specifications/ui/GSD-graduation-start-dialog.md`
 * GSD-FR-TKIF, GSD-FR-ERPB).
 */

import type {
  CliVendor,
  GraduationRun,
  TargetRef,
  TerminalTarget,
  WorkStreamSummary,
  WorktreeEntry,
} from "../../types";
import { sameTarget } from "../terminals";
import { reasonText, vendorName } from "../terminalGroups";
import { isPrSummaryRun } from "./prSummary";
import { runTitle } from "./merge";

/** GRU-FR-GDUL: the stream of a stream run, or the pinned worktree of a direct run. */
export type RunPlace =
  | { kind: "stream"; streamId: string; streamName: string }
  | {
      kind: "direct";
      worktreePath: string;
      worktreeName: string;
      /** The stream whose working copy the worktree is, where it is one. */
      streamId: string | null;
    };

export function runPlaceOf(run: GraduationRun): RunPlace | null {
  const pinned = run.directTarget;
  // GRU-FR-GDUL: a pull run with a stream is a stream run.
  if (pinned && !(run.merge && run.streamId)) {
    return {
      kind: "direct",
      worktreePath: pinned.worktreePath,
      worktreeName: pinned.worktreeName,
      streamId: run.streamId || null,
    };
  }
  return run.streamId
    ? { kind: "stream", streamId: run.streamId, streamName: run.streamName }
    : null;
}

const RESTING: ReadonlySet<GraduationRun["state"]> = new Set([
  "waiting",
  "completed",
  "blocked",
  "interrupted",
  "awaiting_author",
  "discarded",
  "failed",
]);

/** GRU-FR-FITU / GRU-FR-MNHF: whether the action row offers the two buttons. */
export function offersPlaceActions(run: GraduationRun): boolean {
  return RESTING.has(run.state) && !isPrSummaryRun(run) && runPlaceOf(run) !== null;
}

/** GRU-FR-DQCQ: the run's stream where it has one, else its pinned worktree. */
export function terminalTargetOf(place: RunPlace): TargetRef {
  if (place.streamId) return { kind: "work_stream", streamId: place.streamId };
  // A place with no stream is a pinned worktree.
  return { kind: "worktree", path: (place as { worktreePath: string }).worktreePath };
}

/** One listing: what it holds, or why it holds nothing yet. */
export type Listing<T> = readonly T[] | "reading" | "failed";

/** GRU-FR-PHJK: what the two buttons are judged from. */
export interface PlaceFacts {
  streams: Listing<WorkStreamSummary>;
  worktrees: Listing<WorktreeEntry>;
}

export const PLACE_READING = "Reading where this run worked.";
export const PLACE_UNREADABLE = "Where this run worked could not be read.";
export const STREAM_REMOVED = "The work stream of this run was removed.";
export const COPY_GONE = "The working copy of this run is gone.";
export const WORKTREE_GONE = "The worktree of this run is gone.";
export const WORKTREE_NOT_ACTIVE = "The worktree of this run is not the active worktree.";

/** The reason each button is disabled, or null where it can act. */
export interface PlaceBlocks {
  followUp: string | null;
  terminal: string | null;
}

const both = (reason: string): PlaceBlocks => ({ followUp: reason, terminal: reason });

/** GRU-FR-ZXHV / GRU-FR-SHQM. */
export function placeBlocks(place: RunPlace, facts: PlaceFacts): PlaceBlocks {
  const streams = place.streamId ? facts.streams : [];
  const worktrees = place.kind === "direct" ? facts.worktrees : [];
  if (streams === "failed" || worktrees === "failed") return both(PLACE_UNREADABLE);
  if (streams === "reading" || worktrees === "reading") return both(PLACE_READING);
  if (place.streamId) {
    const found = streams.find((s) => s.stream.id === place.streamId);
    if (!found) return both(STREAM_REMOVED);
    if (found.stream.isMissing) return both(COPY_GONE);
  }
  if (place.kind === "direct") {
    const found = worktrees.find((w) => w.path === place.worktreePath);
    if (!found || found.isMissing) return both(WORKTREE_GONE);
    // A terminal does not need the worktree to be the active one.
    if (!found.isActive) return { followUp: WORKTREE_NOT_ACTIVE, terminal: null };
  }
  return { followUp: null, terminal: null };
}

/** GRU-FR-PWJY: the CLI vendor the run used, or why the run gives none. */
export type RunAgent = { vendor: CliVendor; reason: null } | { vendor: null; reason: string };

function isCliVendor(vendor: string): vendor is CliVendor {
  return vendor === "claude_code" || vendor === "codex" || vendor === "opencode";
}

export function runAgent(run: GraduationRun): RunAgent {
  const work = run.workBackend;
  if (work?.kind === "protocol") {
    return { vendor: null, reason: "This run used a protocol agent, which has no agent CLI." };
  }
  const vendor = work?.vendor ?? run.checkpoint?.resume?.vendor;
  if (!vendor) return { vendor: null, reason: "This run records no agent." };
  return isCliVendor(vendor)
    ? { vendor, reason: null }
    : { vendor: null, reason: `The agent “${vendor}” has no agent CLI.` };
}

/** GRU-FR-VWPP: why the target does not offer the vendor, or null where it does. */
export function agentCliBlock(
  vendor: CliVendor,
  target: TargetRef,
  targets: readonly TerminalTarget[],
): string | null {
  const found = targets.find((t) => sameTarget(t.target, target));
  if (!found) return "The checkout of this run is not a terminal target.";
  const kind = found.kinds.find((k) => k.kind === "agent_cli" && k.vendor === vendor);
  if (!kind) return `${vendorName(vendor)} is not available for this target.`;
  return kind.available ? null : reasonText(kind.reason);
}

/** GSD-FR-TKIF / GSD-FR-ERPB: what the start dialog preselects, and its words. */
export interface FollowPreselection {
  choice: { destination: "stream"; streamId: string } | { destination: "direct" } | null;
  statement: string;
}

/**
 * `runs` is the queue's runs, `streams` every listed stream, and
 * `activeWorktreePath` the active worktree. The answer is null while a listing
 * is still read.
 */
export function followPreselection(
  followsRunId: string,
  runs: Listing<GraduationRun>,
  streams: Listing<WorkStreamSummary>,
  activeWorktreePath: string | "reading" | "failed",
): FollowPreselection | null {
  // The dialog sets its resting destination when the streams are read, so no
  // preselection settles before that, of a direct run also (GSD-FR-TKIF).
  if (runs === "reading" || streams === "reading") return null;
  const run = runs === "failed" ? undefined : runs.find((r) => r.id === followsRunId);
  if (!run) return { choice: null, statement: "The followed run could not be read." };
  const unreadable = { choice: null, statement: "The place of the followed run could not be read." };
  const place = runPlaceOf(run);
  if (!place) return unreadable;
  const follows = `This change follows the run “${runTitle(run)}”, which worked in`;
  if (place.kind === "stream") {
    if (streams === "failed") return unreadable;
    const words = `${follows} the work stream “${place.streamName}”.`;
    const found = streams.find((s) => s.stream.id === place.streamId);
    if (!found) return { choice: null, statement: `${words} That stream was removed.` };
    if (found.stream.isMissing) {
      return { choice: null, statement: `${words} The working copy of that stream is gone.` };
    }
    return { choice: { destination: "stream", streamId: place.streamId }, statement: words };
  }
  if (activeWorktreePath === "reading") return null;
  if (activeWorktreePath === "failed") return unreadable;
  const words = `${follows} the worktree “${place.worktreeName}”.`;
  return activeWorktreePath === place.worktreePath
    ? { choice: { destination: "direct" }, statement: words }
    : { choice: null, statement: `${words} That worktree is not the active worktree.` };
}
