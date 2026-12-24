/**
 * The words and the rows of the coverage card (`TCC-task-coverage-card.md`).
 * The backend computes each result (`TCV-task-coverage.md`): this file decides
 * only what shows.
 */
import type { CoverageAnswer, TaskCoverage } from "../../../types";

/** TCC-FR-MXDP: one row of the card. An other requirement has no id. */
export interface CoverageRow {
  key: string;
  id: string | null;
  title: string;
  answer: CoverageAnswer;
}

export function coverageRows(result: TaskCoverage): CoverageRow[] {
  return [
    ...result.requirements.map((r) => ({ key: r.id, id: r.id, title: r.title, answer: r })),
    ...result.other.map((o, i) => ({ key: `other-${i}`, id: null, title: o.text, answer: o })),
  ];
}

export const isGap = (row: CoverageRow): boolean => row.answer.state === "partial" || row.answer.state === "not_covered";

const STATE_WORDS: Readonly<Record<CoverageAnswer["state"], string>> = {
  covered: "covered",
  partial: "partial",
  not_covered: "not covered",
  asks_nothing: "asks for nothing",
};

export const stateWords = (answer: CoverageAnswer): string => STATE_WORDS[answer.state];

/** TCC-FR-MCAW: the status badge, with its tone. */
export function coverageBadge(result: TaskCoverage): { words: string; tone: "ok" | "warn" } {
  switch (result.status) {
    case "enough":
      return { words: "tasks are enough", tone: "ok" };
    case "gaps": {
      const n = coverageRows(result).filter(isGap).length;
      return { words: n === 1 ? "1 gap" : `${n} gaps`, tone: "warn" };
    }
    case "cut":
      return { words: "ticket is too long", tone: "warn" };
  }
}

/** TCC-FR-MXDP. */
export function coverageCount(result: TaskCoverage): string {
  const rows = coverageRows(result).filter((r) => r.answer.state !== "asks_nothing");
  return `${rows.filter((r) => !isGap(r)).length} of ${rows.length} requirements covered`;
}

/** The name of a source: its change request, or the path of a specification. */
export const sourceName = (result: TaskCoverage, id: string): string =>
  result.changeRequests.find((c) => c.id === id)?.name ?? id;

/** TCC-FR-RBNZ: how many gaps the card shows at first. */
export const FIRST_GAPS = 5;

/** TCC-FR-VKMZ, TCC-FR-BSGM: what else the author can want to know, one line each. */
export function coverageNotes(result: TaskCoverage): string[] {
  const found = result.other.length;
  const quiet = result.requirements.filter((r) => r.state === "asks_nothing").length;
  return [
    ...(result.status === "cut" ? ["The ticket is longer than 19,000 characters, so the agent cannot read all of it."] : []),
    ...(found > 0 ? [`${found} ${found === 1 ? "requirement" : "requirements"} found by the agent in the text.`] : []),
    ...(quiet > 0 ? [`${quiet} ${quiet === 1 ? "entry asks" : "entries ask"} for nothing, as the agent read it.`] : []),
    ...result.unused.map((id) => `Serves no requirement: ${sourceName(result, id)}`),
    ...result.notJudged.map((n) => `No change request to check: ${n.name}`),
  ];
}

/** TCC-FR-GLYR: the text that asks for the check. */
export const coverageRequest = (featureName: string): string =>
  `Check if the change requests of "${featureName}" are enough for its whole ticket.`;
