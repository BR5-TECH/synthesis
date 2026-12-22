/**
 * FRT-FR-BJLJ: an agent message of the docked discussion that names an option
 * of the open question puts that option in the author's answer. It selects the
 * option and adds the message as the note of the question. It submits nothing.
 */
import { recallAnswer, rememberAnswer } from "../../../state/escalationDrafts";
import { holdsOpenToolEscalation } from "../../../state/graduation/liveEscalation";
import type { Comment, GraduationRun } from "../../../types";

/**
 * The open question of the run: the first one with no option selected, else
 * the first. FRT-FR-LNLO: a run at rest on its escalation has one, and so does
 * a run that holds an open tool-form escalation.
 */
export function openQuestion(run: GraduationRun): { position: number; options: number } | null {
  const questions = run.escalation?.questions ?? [];
  const answerable = run.state === "awaiting_author" || holdsOpenToolEscalation(run);
  if (!answerable || questions.length === 0) return null;
  const open = questions.find((q) => recallAnswer(run.id, q.position).selected === null) ?? questions[0];
  return { position: open.position, options: open.options.length };
}

/** The options of the open question that one agent message names, each once, in the order named. */
export function namedOptions(body: string, options: number): number[] {
  const out: number[] = [];
  for (const match of body.matchAll(/\boption\s+(\d+)\b/gi)) {
    const n = Number(match[1]);
    if (n >= 1 && n <= options && !out.includes(n)) out.push(n);
  }
  return out;
}

/** The newest agent message of a thread, or null. */
export function newestAgentMessage(comments: readonly Comment[]): Comment | null {
  for (let i = comments.length - 1; i >= 0; i -= 1) {
    if (comments[i].author.kind === "agent") return comments[i];
  }
  return null;
}

/** FRT-FR-BJLJ: select option `n` of the question and add the message as its note. */
export function putOption(runId: string, position: number, n: number, message: string): void {
  const held = recallAnswer(runId, position);
  rememberAnswer(runId, position, { ...held, selected: n, ownWords: false, note: message });
}
