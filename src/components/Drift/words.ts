/** The words of the drift review (`DRV-drift-review.md`). Pure. */
import { editsOf } from "../../state/driftRules";
import type { DriftEntry, DriftRefusal } from "../../state/driftChecks";
import { interruptionCause } from "../../state/graduation/stages";
import type { DriftCheck, DriftCheckSummary, DriftDifference, DriftKind, DriftLevel, DriftPart, DriftSide } from "../../types";

export const count = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`;

export const STEP_NAMES: Readonly<Record<DriftKind, string>> = {
  old_text: "Old text",
  missing_work: "Missing work",
  your_call: "Your call",
};

export const LEVEL_NAMES: Readonly<Record<DriftLevel, string>> = { hld: "HLD", specification: "Specification", code: "Code" };

/** DRV-FR-SHCD: the title counts all the open differences of the step. */
export function titleOf(step: DriftKind, open: number): string {
  if (open === 0) return "Nothing is left in this step";
  return step === "old_text"
    ? `You decided ${count(open, "thing")} later than the HLD`
    : `The HLD promises ${count(open, "thing")} that ${open === 1 ? "is" : "are"} not built`;
}

export const LEADS: Readonly<Record<"old_text" | "missing_work", string>> = {
  old_text: "The specifications and the code follow your newer decision. Only the HLD text is old.",
  missing_work: "I set what I would do, and why. Change what you see differently.",
};

/** DRV-FR-ZACW: the decision, and how much text it changes. */
export function decisionWords({ decision, answers }: DriftDifference): string {
  const edits = answers.built.edits.length;
  return [decision ? `You decided this in ${decision.name}.` : null, edits > 1 ? `Changes ${edits} sentences.` : null].filter(Boolean).join(" ");
}

const placesOf = (entries: readonly DriftEntry[]) => entries.reduce((n, e) => n + editsOf(e.difference, e.answer).length, 0);

/** DRV-FR-ZDSK: what the primary act of the first step does. */
export function updateWords(rows: readonly DriftDifference[]): string {
  const places = rows.reduce((n, d) => n + d.answers.built.edits.length, 0);
  return places > 0 ? `Update the HLD in ${count(places, "place")}` : `Confirm ${count(rows.length, "thing")}`;
}

/** DRV-FR-ZDSK: which of the answers also make work. */
export function workWords(rows: readonly DriftDifference[]): string {
  const n = rows.filter((d) => d.answers.built.work).length;
  return n === 0 ? "" : `${n} of them also ${n === 1 ? "makes" : "make"} work for the plan.`;
}

/** DRV-FR-UKJH: what is built, dropped, and left for later. */
export function choiceWords(entries: readonly Pick<DriftEntry, "answer">[]): string {
  const n = (answer: string) => entries.filter((e) => e.answer === answer).length;
  return [
    n("design") > 0 ? `${n("design")} to build` : null,
    n("built") > 0 ? `${n("built")} to drop from the HLD` : null,
    n("later") > 0 ? `${n("later")} for later` : null,
  ]
    .filter(Boolean)
    .join(", ");
}

/** DRV-FR-APTU: what an act did. */
export function doneWords(entries: readonly DriftEntry[]): string {
  const [first] = entries;
  if (first?.difference.kind === "your_call") {
    if (first.answer === "keep") return "Both stay.";
    if (first.answer === "later") return "Left for later.";
    return `You answered “${first.difference.answers[first.answer].label}”.`;
  }
  if (entries.every((e) => e.difference.kind === "old_text")) {
    const places = placesOf(entries);
    return places > 0 ? `The HLD is updated in ${count(places, "place")}.` : `${count(entries.length, "thing")} confirmed.`;
  }
  return `${choiceWords(entries)}.`;
}

/** DRV-FR-KMMA: the reason of a refusal, and what helps. */
export function refusalWords({ code, message }: DriftRefusal): { text: string; act: string | null } {
  switch (code) {
    case "proposal_pending":
      return { text: "Other edits of this file wait for you, so nothing was changed.", act: "Open the edits" };
    case "text_changed":
      return { text: "The HLD text changed after the check, so this edit does not fit any more.", act: "Open the HLD" };
    case "difference_changed":
      return { text: "This text changed after you read it. Read it again, and decide.", act: null };
    default:
      return { text: message, act: null };
  }
}

/** DRV-FR-ZLVO: the name of the place of a quote. */
export function placeWords({ path, line, ref }: DriftSide): string {
  const file = path?.split("/").pop() ?? "";
  return `${ref ? `${ref} in ` : ""}${file}${line ? `, line ${line}` : ""}`;
}

/** DRV-FR-CFBP: the part that the agent compares now. */
export function runningWords(check: DriftCheck): string {
  if (check.summary.state === "waiting") return "The check waits for its turn.";
  if (check.parts.length === 0) return "The agent divides the work into parts.";
  const at = check.parts.findIndex((part) => part.state === "waiting");
  return at < 0 ? "The check ends now." : `Comparing ${check.parts[at].title} now, part ${at + 1} of ${check.parts.length}`;
}

/** The cause of a part that was not checked, in words. */
function causeWords(cause: string | null): string {
  if (cause === "drift_escalated") return "the agent asked a question in place of an answer";
  if (cause === "agent_reported_failure") return "the agent could not do it";
  return interruptionCause(cause as Parameters<typeof interruptionCause>[0]) ?? "the agent gave no answer that can be used";
}

/** DRV-FR-WSFY: one line for each thing that was not checked. */
export const notCheckedWords = (parts: readonly DriftPart[]): string[] =>
  parts.flatMap((part) => [
    ...(part.state === "not_checked" ? [`${part.title} is not checked, because ${causeWords(part.cause)}.`] : []),
    ...part.notChecked.map(({ what, why }) => `Not checked in ${part.title}: ${what}. ${why}`),
  ]);

/** DRV-FR-TJEM: how many parts are checked, and how many are left. */
export function partsWords({ parts }: DriftCheckSummary): string {
  if (parts.left === 0) return parts.total === 1 ? "The one part of the check is compared." : `All ${parts.total} parts of the check are compared.`;
  return `${parts.checked} of ${count(parts.total, "part")} ${parts.checked === 1 ? "is" : "are"} checked, and ${parts.left} ${parts.left === 1 ? "is" : "are"} left.`;
}
