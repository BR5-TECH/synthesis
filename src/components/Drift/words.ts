/** The words of the drift review (`DRV-drift-review.md`). Pure. */
import { bestOf, editsOf, type DriftStep } from "../../state/driftRules";
import type { DriftEntry, DriftRefusal } from "../../state/driftChecks";
import { interruptionCause } from "../../state/graduation/stages";
import type { DriftArea, DriftCheck, DriftCheckSummary, DriftDifference, DriftLevel, DriftPart, DriftSide } from "../../types";

export const count = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`;

export const STEP_NAMES: Readonly<Record<DriftStep, string>> = {
  old_text: "Old text",
  missing_work: "Missing work",
  your_call: "Your call",
  small: "Small corrections",
};

export const LEVEL_NAMES: Readonly<Record<DriftLevel, string>> = { hld: "HLD", feature: "Feature", specification: "Specification", code: "Code", test: "Test" };

/** DCC-FR-RKJG: what a check compared. */
export const AREA_NAMES: Readonly<Record<DriftArea, string>> = {
  design: "HLD and features with the specifications",
  built: "HLD and specifications with the code and the tests",
};

/** DRV-FR-SHCD: the title counts all the open differences of the step. */
export function titleOf(step: DriftStep, open: readonly Pick<DriftDifference, "kind">[]): string {
  if (open.length === 0) return "Nothing is left in this step";
  if (step === "small") return count(open.length, "small correction");
  if (step === "old_text") return `You decided ${count(open.length, "thing")} later than the HLD`;
  // A missing test is one row for a part of the product.
  const tests = open.filter((d) => d.kind === "missing_test").length;
  const promises = open.length - tests;
  return [
    promises > 0 ? `${count(promises, "promise")} ${promises === 1 ? "is" : "are"} not built` : null,
    tests > 0 ? `${count(tests, "part")} ${tests === 1 ? "has" : "have"} untested behaviors` : null,
  ]
    .filter(Boolean)
    .join(", and ");
}

/** The muted line of a row of **Missing work**: what the author does not know of it, and the reason of the agent. */
export function reasonWords({ gap, recommended }: DriftDifference): string {
  const state = gap === "closed" ? "The feature is closed." : gap === "no_task" ? "No task holds it." : null;
  return [state, recommended?.reason].filter(Boolean).join(" ");
}

/** One sentence under the title, on what stands in the step. */
export function leadOf(step: DriftStep, area: DriftArea): string {
  if (step === "small") return "None of them changes the HLD. A short look is enough.";
  if (step === "missing_work") return "I set what I would do, and why. Change what you see differently.";
  return `The specifications ${area === "design" ? "follow" : "and the code follow"} your newer decision. Only the HLD text is old.`;
}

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

/** DRV-FR-UKJH: what is built, dropped, tested, and left for later. */
export function choiceWords(entries: readonly DriftEntry[]): string {
  const n = (answer: string, isTest: boolean) => entries.filter((e) => e.answer === answer && (e.difference.kind === "missing_test") === isTest).length;
  const later = n("later", false) + n("later", true);
  return [
    n("design", false) > 0 ? `${n("design", false)} to build` : null,
    n("built", false) > 0 ? `${n("built", false)} to drop` : null,
    n("design", true) > 0 ? `tests for ${count(n("design", true), "part")}` : null,
    n("built", true) > 0 ? `no tests for ${count(n("built", true), "part")}` : null,
    later > 0 ? `${later} for later` : null,
  ]
    .filter(Boolean)
    .join(", ");
}

/** DRV-FR-DROF: what follows from the recommended answers of the small corrections. */
export function correctionWords(rows: readonly DriftDifference[]): string {
  const n = rows.filter((d) => d.answers[bestOf(d)].work).length;
  return `${n > 0 ? `${count(n, "correction")} for the plan. ` : ""}You can undo it.`;
}

/** DRV-FR-APTU: what an act did. */
export function doneWords(entries: readonly DriftEntry[]): string {
  const [first] = entries;
  if (first?.answer === "keep") return "Both stay.";
  const kind = first?.difference.kind;
  if (kind === "your_call" && first.answer === "later") return "Left for later.";
  // The other answer of a small correction is taken for one row alone.
  if ((kind === "your_call" || kind === "small") && first.answer !== "later" && !(kind === "small" && first.answer === bestOf(first.difference))) {
    return `You answered “${first.difference.answers[first.answer].label.replace(/`/g, "")}”.`;
  }
  if (kind === "small") return `${count(entries.length, "small correction")} taken.`;
  if (entries.every((e) => e.difference.kind === "old_text")) {
    const places = placesOf(entries);
    return places > 0 ? `The HLD is updated in ${count(places, "place")}.` : `${count(entries.length, "thing")} confirmed.`;
  }
  const words = choiceWords(entries);
  return `${words.charAt(0).toUpperCase()}${words.slice(1)}.`;
}

/** DRV-FR-KMMA: the reason of a refusal, and what helps. */
export function refusalWords({ code, message, by }: DriftRefusal, agent: string): { text: string; act: string | null } {
  switch (code) {
    case "proposal_pending":
      return { text: "Other edits of this file wait for you, so nothing was changed.", act: "Open the edits" };
    case "text_changed":
      return {
        text: by === "answer" ? "Another answer of yours changed this sentence." : "The HLD text changed after the check, so this edit does not fit any more.",
        act: `Ask ${agent} for a new text`,
      };
    case "difference_changed":
      return { text: "This text changed after you read it. Read it again, and decide.", act: null };
    default:
      return { text: message, act: null };
  }
}

/** DRV-FR-ZLVO: the name of the place of a quote. */
export function placeWords({ path, line, ref }: Pick<DriftSide, "path" | "ref"> & Partial<Pick<DriftSide, "line">>): string {
  const file = path?.split("/").pop() ?? "";
  return `${ref ? `${ref} in ` : ""}${file}${line ? `, line ${line}` : ""}`;
}

/** The promises that open tasks hold. It asks for nothing. Empty where there is none. */
export const plannedWords = ({ planned }: Pick<DriftCheckSummary, "planned">): string =>
  planned === 0 ? "" : planned === 1 ? "1 more promise is in an open task." : `${planned} more promises are in open tasks.`;

/** DRV-FR-CFBP, DRV-FR-VSMC: the part that is compared now. The default agent compares the design itself. */
export function runningWords(check: DriftCheck, agent: string): string {
  if (check.summary.state === "waiting") return "The check waits for its turn.";
  const at = check.parts.findIndex((part) => part.state === "waiting");
  if (check.summary.area === "design") {
    // It reports each part when it is compared, so the next one can have no name yet.
    return at < 0 ? `${agent} compares the documents now.` : `${agent} compares ${check.parts[at].title} now, part ${at + 1} of ${check.parts.length}`;
  }
  if (check.parts.length === 0) return "The agent divides the work into parts.";
  return at < 0 ? "The check ends now." : `Comparing ${check.parts[at].title} now, part ${at + 1} of ${check.parts.length}`;
}

/** The cause of a part that was not checked, in words. */
function causeWords(cause: string | null): string {
  if (cause === null) return "the agent gave no reason";
  if (cause === "drift_escalated") return "the agent asked a question in place of an answer";
  if (cause === "agent_reported_failure") return "the agent could not do it";
  return interruptionCause(cause as Parameters<typeof interruptionCause>[0]) ?? "the agent gave no answer that can be used";
}

/** DRV-FR-WSFY: what was not checked, by the part it belongs to. The words of the agent say more than a missing cause. */
export const notCheckedIn = (parts: readonly DriftPart[]): { title: string; things: { what: string; why: string }[] }[] =>
  parts
    .map(({ title, state, cause, notChecked }) => ({
      title,
      things: [...(state === "not_checked" && (cause !== null || notChecked.length === 0) ? [{ what: "The full part", why: `Because ${causeWords(cause)}.` }] : []), ...notChecked],
    }))
    .filter(({ things }) => things.length > 0);

export const notCheckedWords = (n: number): string => `${count(n, "thing")} ${n === 1 ? "was" : "were"} not checked.`;

/** DRV-FR-PUZE: the open differences of earlier checks. Empty where there is none. */
export const knownWords = ({ knownOpen }: Pick<DriftCheckSummary, "knownOpen">): string =>
  knownOpen === 0 ? "" : `${count(knownOpen, "known difference")} ${knownOpen === 1 ? "is" : "are"} still open.`;

/** DRV-FR-TJEM: how many parts are checked, and how many are left. */
export function partsWords({ parts, end }: Pick<DriftCheckSummary, "parts" | "end">, agent: string): string {
  if (parts.left === 0) return parts.total === 1 ? "The one part of the check is compared." : `All ${parts.total} parts of the check are compared.`;
  // DRF-FR-QEZN.
  const early = end === "turn_end" ? `${agent} stopped before the end. ` : "";
  return `${early}${parts.checked} of ${count(parts.total, "part")} ${parts.checked === 1 || parts.total === 1 ? "is" : "are"} checked, and ${parts.left} ${parts.left === 1 ? "is" : "are"} left.`;
}
