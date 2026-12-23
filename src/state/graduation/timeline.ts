/**
 * The passes of a run, as the pass strip and the timeline show them
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-GZJJ, RTL-FR-AALI,
 * RTL-FR-OREM, RTL-FR-LPTR, RTL-FR-JMEL, RTL-FR-YXWK, RTL-FR-CSZH,
 * RTL-FR-PDYN).
 *
 * Pure functions of a run as the backend reports it. Nothing here reads a log.
 */

import type { GraduationRun, PriorCheck } from "../../types/graduation";
import type { PassRecord } from "../../types/graduationObservability";
import { hasReadableProgress } from "../../types/graduationObservability";
import { runFindings, severityCounts, type RunFinding, type SpeakingSteps } from "./findings";
import type { TurnSteps } from "./snapshot";
import { holdsOpenToolEscalation } from "./liveEscalation";
import { interruptionCause, passOf, stageDescriptorsFor } from "./stages";
import { isPlanRestRecord } from "./planRest";
import { isDoneState } from "../../types/graduation";

/** RTL-FR-LPTR: what one entry of the timeline shows. */
export type EntryState =
  | "waiting"
  | "working"
  | "done"
  | "revise"
  | "question"
  | "stopped"
  | "blocked"
  | "failed";

/** RTL-FR-LPTR: the state in words. */
export function entryStateLabel(state: EntryState): string {
  switch (state) {
    case "revise":
      return "asked for a revision";
    case "question":
      return "waiting for you";
    default:
      return state;
  }
}

/** The two phases of a pass. */
export type PhaseKind = "work" | "review";

/** The stage of `GOB-graduation-observability.md` that each phase is. */
export const PHASE_STAGE: Record<PhaseKind, "working" | "review"> = {
  work: "working",
  review: "review",
};

/** RTL-FR-GZJJ: the words of a run's two phases. */
export function phaseWords(run: GraduationRun): Record<PhaseKind, string> {
  if (!run.merge && !run.openspec) return { work: "work", review: "review" };
  const stages = stageDescriptorsFor(run);
  const label = (id: string, fallback: string) =>
    (stages.find((stage) => stage.id === id)?.label ?? fallback).toLowerCase();
  const work = label("working", "work");
  // A propose run is a draft run, and has the words of one.
  return { work: work === "working" ? "work" : work, review: label("review", "review") };
}

/** RTL-FR-AALI: the label of the end of a run. */
export function endLabel(run: GraduationRun): string {
  const label = stageDescriptorsFor(run).find((stage) => stage.id === "done")?.label ?? "Done";
  const pull = run.merge?.pull;
  // "Done, failed" says two things. The other kinds of run have a label of
  // their own for an end without a result (GOB-FR-CAXV).
  if (label === "Done" && (run.state === "failed" || run.state === "discarded")) return "Ended";
  if (!pull) return label;
  const done = pull.source === "default_branch" ? "updated" : "pulled";
  return label === "Merged" ? done[0].toUpperCase() + done.slice(1) : `Not ${done}`;
}

/** One pass of a run. */
export interface PassView {
  pass: number;
  record: PassRecord | null;
  /** The pass the run is on. */
  current: boolean;
  work: EntryState;
  review: EntryState;
  /** The verdict of its review, or null while it has none. */
  verdict: "ready" | "advisory" | "revise" | null;
  /** RTL-FR-YXWK: the short cause of a stop, or null. */
  cause: string | null;
  /** The findings that its review raised. */
  raised: RunFinding[];
  /** The review's re-check of the findings that were open. */
  rechecks: PriorCheck[];
}

/**
 * RTL-FR-LPTR: whether the run has left the queue. One that the author discarded
 * in the queue made no pass.
 */
export function hasStarted(run: GraduationRun): boolean {
  if (run.state === "working" || run.state === "reviewing") return true;
  const record = run.observability;
  return (
    (record?.passes ?? []).length > 0 ||
    (record?.stageHistory ?? []).some((move) => move.from !== "queued" || move.to === "working")
  );
}

/** RTL-FR-YXWK: the short cause of a stop, or null where the run names none. */
function stopCause(run: GraduationRun): string | null {
  if (run.state === "interrupted") {
    return run.interruption ? interruptionCause(run.interruption.reason) : null;
  }
  if (run.state !== "awaiting_author" || !run.rest) return null;
  if (run.rest.reason === "total_time_limit") return "the run reached its total time limit";
  if (run.rest.reason === "checks_not_passed") return "the required checks did not pass";
  return isPlanRestRecord(run.rest) ? "the plan needs your decision" : null;
}

/** RTL-FR-JMEL: the phase the run stands in, or null where it stands in none. */
function phaseStoodIn(run: GraduationRun): PhaseKind | null {
  const record = run.observability;
  if (!record) return null;
  let stage = record.currentStage;
  if (stage === "done") {
    const moves = record.stageHistory ?? [];
    stage = moves[moves.length - 1]?.from ?? "done";
  }
  // A run sent round again stands in the queue, and resumes at a phase.
  if (stage === "queued" && (record.passes ?? []).length > 0) {
    return run.checkpoint?.resumePart === "review" ? "review" : "work";
  }
  if (stage === "review") return "review";
  return stage === "working" ? "work" : null;
}

/** How a run that does not work, and asks nothing, rests in the phase it stands in. */
function restState(run: GraduationRun): EntryState {
  switch (run.state) {
    case "queued":
      return "waiting";
    case "awaiting_author":
      return run.blocker ? "blocked" : "stopped";
    case "blocked":
      return "blocked";
    case "failed":
      return "failed";
    default:
      return "stopped";
  }
}

/** The verdict that a pass record holds, where it still speaks for the pass. */
function verdictOf(record: PassRecord | null, current: boolean) {
  if (!record?.verdict) return null;
  // OPU-FR-FDCW: a review that finds the plan wrong leaves its pass open. The
  // run is then in the work of the same pass again, which has no verdict yet.
  if (record.status === "working" && current) return null;
  if (record.verdict === "ready") return "ready" as const;
  return record.advisory ? ("advisory" as const) : ("revise" as const);
}

/** The state that a review with a verdict shows. */
function verdictState(verdict: "ready" | "advisory" | "revise"): EntryState {
  return verdict === "revise" ? "revise" : "done";
}

/**
 * GEA-FR-KMVR, RTL-FR-HJEI: the phase of the turn whose question waits, or null.
 * The run rests on it, or its turn asked and still runs (GRU-FR-TWVA).
 */
export function askingPhase(run: GraduationRun): PhaseKind | null {
  if (!run.escalation) return null;
  if (run.state !== "awaiting_author" && !holdsOpenToolEscalation(run)) return null;
  return run.escalation.origin === "review" ? "review" : "work";
}

function currentStates(
  run: GraduationRun,
  verdict: PassView["verdict"],
): { work: EntryState; review: EntryState } {
  const asking = askingPhase(run);
  if (asking === "work") return { work: "question", review: "waiting" };
  if (asking === "review") return { work: "done", review: "question" };
  if (run.state === "working") return { work: "working", review: "waiting" };
  if (run.state === "reviewing") return { work: "done", review: "working" };
  if (verdict !== null) return { work: "done", review: verdictState(verdict) };
  const phase = phaseStoodIn(run);
  if (phase === null) return { work: "waiting", review: "waiting" };
  const rest = restState(run);
  return phase === "work"
    ? { work: rest, review: "waiting" }
    : { work: "done", review: rest };
}

/**
 * RTL-FR-LPTR: the passes a run has made, and the one it is on, in order.
 * Empty before the first dispatch.
 */
export function passViews(run: GraduationRun): PassView[] {
  if (!hasReadableProgress(run.observability)) return [];
  const records = new Map<number, PassRecord>();
  // A pass that has two records shows the later one.
  for (const record of run.observability?.passes ?? []) records.set(record.pass, record);
  if (!hasStarted(run)) return [];
  const now = passOf(run);
  const findings = runFindings(run);
  const numbers = [...new Set([...records.keys(), now])].filter((pass) => pass <= now);
  return numbers
    .sort((a, b) => a - b)
    .map((pass) => {
      const record = records.get(pass) ?? null;
      const current = pass === now;
      const verdict = verdictOf(record, current);
      const states = current
        ? currentStates(run, verdict)
        : { work: "done" as const, review: verdict ? verdictState(verdict) : ("stopped" as const) };
      const stopped = states.work === "stopped" || states.review === "stopped";
      return {
        pass,
        record,
        current,
        ...states,
        verdict,
        cause: current && stopped ? stopCause(run) : null,
        raised: findings.filter((finding) => finding.pass === pass),
        rechecks: verdict === null ? [] : (record?.priorFindings ?? []),
      };
    });
}

/** RTL-FR-FZHV: whether a turn of this pass was ever dispatched. */
export function hasBegun(view: PassView): boolean {
  return view.record !== null || view.work !== "waiting" || view.review !== "waiting";
}

/** RTL-FR-OREM: one box of the strip. */
export interface StripPass {
  pass: number;
  /** Null before the first dispatch. */
  view: PassView | null;
  /** The last pass of a window of two or more. */
  last: boolean;
}

/** RTL-FR-OREM: the passes from the floor of the budget window to the present one. */
export function stripPasses(run: GraduationRun, views: readonly PassView[]): StripPass[] {
  const floor = Math.max(1, run.checkpoint?.passFloor ?? 1);
  const limit = Math.max(floor, run.checkpoint?.passLimit ?? 0);
  const now = views[views.length - 1]?.pass ?? floor;
  const first = Math.min(floor, now);
  return Array.from({ length: now - first + 1 }, (_, at) => first + at).map((pass) => ({
    pass,
    view: views.find((view) => view.pass === pass) ?? null,
    last: pass === limit && limit > floor,
  }));
}

/** RTL-FR-GVKW: how many passes the run can still make after the present one. */
export function passesLeft(run: GraduationRun, views: readonly PassView[]): number {
  const view = views[views.length - 1];
  if (!view || ["completed", "waiting", "failed", "discarded"].includes(run.state)) return 0;
  // Such a review sends the run to its end.
  if (view.verdict === "ready" || view.verdict === "advisory") return 0;
  return Math.max(0, (run.checkpoint?.passLimit ?? 0) - view.pass);
}

/** RTL-FR-SFJU: whether the budget holds no pass after `pass`. */
export function isLastPass(run: GraduationRun, pass: number): boolean {
  return pass >= (run.checkpoint?.passLimit ?? 0);
}

/**
 * RTL-FR-PDYN: the findings a pass started with: those of earlier passes that
 * its own review re-checked, or, before that review, those that are open.
 */
export function carriedInto(run: GraduationRun, view: PassView): RunFinding[] {
  const earlier = runFindings(run).filter((finding) => finding.pass < view.pass);
  if (view.rechecks.length > 0) {
    const ids = new Set(view.rechecks.map((check) => check.id));
    return earlier.filter((finding) => ids.has(finding.id));
  }
  return view.current && view.verdict === null
    ? earlier.filter((finding) => finding.status === "open")
    : [];
}

/**
 * RTL-FR-OSCH: the findings that the review of the current pass re-checks: every
 * finding that is open, one that this pass raised already included.
 */
export function openFindings(run: GraduationRun): RunFinding[] {
  return runFindings(run).filter((finding) => finding.status === "open");
}

/**
 * RTL-FR-FZZP: the steps that speak for the open findings. Steps that are older
 * than the latest verdict say nothing of the findings it left open. Such steps
 * stand in a pass with a verdict, and in one that a review sent back to its own
 * work (OPU-FR-FDCW).
 */
export function speakingSteps(
  run: GraduationRun,
  view: PassView | null,
  read: { steps: TurnSteps; atMs: number | null } | null,
): SpeakingSteps {
  const live = run.state === "working";
  if (!read || !view || view.verdict !== null) return { steps: null, live };
  const sentBack = (run.observability?.stageHistory ?? [])
    .filter((move) => move.from === "review" && move.pass === view.pass)
    .map((move) => Date.parse(move.at))
    .filter((at) => !Number.isNaN(at));
  const older = read.atMs !== null && sentBack.some((at) => (read.atMs as number) < at);
  return { steps: older ? null : read.steps, live };
}

/**
 * RTL-FR-XUCR: the steps that speak for the conflicts, which no verdict
 * changes: those of the work turn of the current pass.
 */
export function conflictSteps(run: GraduationRun, steps: TurnSteps | null): SpeakingSteps {
  return { steps, live: run.state === "working" };
}

/** RTL-FR-CSZH: the sentence under an earlier pass, from counts alone. */
export function passSentence(view: PassView): string {
  const counts = severityCounts(view.raised.map((held) => held.finding));
  if (!counts) return "";
  const open = view.raised.filter((held) => held.status === "open").length;
  return open > 0 ? `${counts}. ${open} still open.` : `${counts}.`;
}

/** RTL-FR-LNPK: how many findings a review gave: the new and the unresolved ones. */
export function reviewFindingCount(view: PassView): number {
  const raised = view.record?.findings.length ?? 0;
  return raised + view.rechecks.filter((check) => check.status === "unresolved").length;
}

/** `1 finding`, `3 findings`. */
export function findingsWord(count: number): string {
  return count === 1 ? "1 finding" : `${count} findings`;
}

/** RTL-FR-FDNN, RTL-FR-GJAC: where the proof step of a run stands, or null. */
export function proofEntryState(run: GraduationRun): EntryState | null {
  const state = run.proof?.state ?? "off";
  if (run.state === "proving") return "working";
  // POD-FR-HERX: a stop in the proof turn rests the run at the proof step.
  if (run.state === "interrupted" && run.checkpoint?.resumePart === "proof") return "stopped";
  switch (state) {
    case "running":
      return "working";
    case "saved":
      return "done";
    case "missing":
      return "failed";
    case "pending":
      return "waiting";
    default:
      return null;
  }
}

/** RTL-FR-GJAC: where the end of a run stands. */
export function endEntryState(run: GraduationRun, views: readonly PassView[]): EntryState {
  if (isDoneState(run.state)) return "done";
  if (run.state === "failed") return "failed";
  if (run.state === "discarded") return "stopped";
  // A `ready` review whose result could not be written: the run rests after it.
  const last = views[views.length - 1];
  const settled = last?.verdict === "ready" || last?.verdict === "advisory";
  return settled && run.state === "blocked" ? "blocked" : "waiting";
}

/** RTL-FR-GJAC: whether the run rests because its review spent the budget. */
export function restsOnSpentBudget(run: GraduationRun, views: readonly PassView[]): boolean {
  const last = views[views.length - 1];
  return (
    run.state === "awaiting_author" &&
    !run.escalation &&
    !run.blocker &&
    !run.rest &&
    last?.verdict === "revise"
  );
}
