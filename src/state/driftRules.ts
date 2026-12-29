/**
 * Which differences of a drift check show (`DRV-drift-review.md` DRV-FR-PFOO,
 * DRV-FR-SHCD). Pure: a check and what the author did with it go in.
 */
import type { DriftAnswerKey, DriftCheck, DriftDecision, DriftDifference, DriftKind, HldEdit } from "../types";

/** DRV-FR-PFOO: the three steps, in their order. */
export const DRIFT_STEPS: readonly DriftKind[] = ["old_text", "missing_work", "your_call"];

/** DRV-FR-SHCD: how many differences a step shows at a time. */
export const SET_SIZE = 10;

/** The part of the view that the rules read and write. */
export interface DriftPlace {
  step: DriftKind | null;
  /** The author opened the step, so it stays also where nothing is open in it. */
  isChosen: boolean;
  /** The differences that show, by id. The set stays until the author acts on it. */
  shown: readonly string[];
  /** DRF-FR-JBVR: what the author left for later. It is open still. */
  later: ReadonlySet<string>;
}

const isOpen = (d: DriftDifference): boolean => d.state === "open";

/** The steps that this check has. */
export const stepsOf = (check: DriftCheck): DriftKind[] =>
  DRIFT_STEPS.filter((step) => check.differences.some((d) => d.kind === step));

export const openIn = (check: DriftCheck, step: DriftKind): DriftDifference[] =>
  check.differences.filter((d) => d.kind === step && isOpen(d));

export const openTotal = ({ summary: { open } }: DriftCheck): number => open.oldText + open.missingWork + open.yourCall;

/** What a step still asks: its open differences without the ones for later. */
const queueOf = (check: DriftCheck, step: DriftKind, later: ReadonlySet<string>): string[] =>
  openIn(check, step)
    .filter((d) => !later.has(d.id))
    .map((d) => d.id);

/** The shown differences that the act of the step answers. */
export function toAnswer(check: DriftCheck, { step, shown, later }: DriftPlace): DriftDifference[] {
  return shown
    .map((id) => check.differences.find((d) => d.id === id))
    .filter((d): d is DriftDifference => d !== undefined && isOpen(d) && d.kind === step && !later.has(d.id));
}

/** The first step from `after` on that asks something, and then the ones before it. */
function nextStep(check: DriftCheck, later: ReadonlySet<string>, after: DriftKind | null): DriftKind | null {
  const from = after === null ? 0 : DRIFT_STEPS.indexOf(after);
  return [...DRIFT_STEPS.slice(from), ...DRIFT_STEPS.slice(0, from)].find((step) => queueOf(check, step, later).length > 0) ?? null;
}

/**
 * The place after the check changed. What shows stays, a decided difference
 * leaves, and new ones fill the set. A step that asks nothing more gives way to
 * the next one, unless the author opened it.
 */
export function settle(check: DriftCheck, place: DriftPlace): DriftPlace {
  const { later, isChosen } = place;
  let { step } = place;
  // DRV-FR-QITE: a row that moved to Your call keeps its place until the act.
  const stays = (id: string) => {
    const d = check.differences.find((x) => x.id === id);
    if (!d || !isOpen(d) || later.has(id)) return false;
    return d.kind === step || (d.kind === "your_call" && step !== null);
  };
  let shown = place.shown.filter(stays);
  if (shown.length === 0 && !(isChosen && step !== null) && (step === null || queueOf(check, step, later).length === 0)) {
    const steps = stepsOf(check);
    step = nextStep(check, later, step) ?? steps[steps.length - 1] ?? null;
  }
  if (step !== null) {
    const size = step === "your_call" ? 1 : SET_SIZE;
    const more = queueOf(check, step, later).filter((id) => !shown.includes(id));
    shown = [...shown, ...more].slice(0, Math.max(size, shown.length));
  }
  const same = shown.length === place.shown.length && shown.every((id, i) => id === place.shown[i]);
  return { step, isChosen, later, shown: same ? place.shown : shown };
}

/** DRV-FR-JBEV: the position of the asked question, and how many there are. */
export function positionOf(check: DriftCheck, id: string, later: ReadonlySet<string>): { at: number; of: number } {
  const all = check.differences.filter((d) => d.kind === "your_call");
  const before = all.filter((d) => d.id !== id && (!isOpen(d) || later.has(d.id))).length;
  return { at: before + 1, of: all.length };
}

/** The HLD edits that an answer makes. */
export const editsOf = (d: DriftDifference, answer: DriftDecision | null): HldEdit[] =>
  answer === "design" || answer === "built" ? d.answers[answer].edits : [];

/** How many places of the HLD the answers of a check updated. A kept difference changes none. */
export const placesOf = (check: DriftCheck): number =>
  check.differences.filter((d) => d.state !== "open").reduce((n, d) => n + editsOf(d, d.answer).length, 0);

/** DRV-FR-GNRR: the choice of a row before the author changes it. */
export function firstChoice(d: DriftDifference): DriftAnswerKey | "later" {
  return d.recommended?.answer ?? "later";
}

/** DRF-FR-KNXC: what **Undo** of a decided check can take back. */
export const undoable = (check: DriftCheck): string[] =>
  check.differences.filter((d) => d.state === "decided" || d.state === "to_plan" || d.state === "kept").map((d) => d.id);
