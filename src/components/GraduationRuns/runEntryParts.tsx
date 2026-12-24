/**
 * What a row of an agent note and a row of a follow-up share
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-LKDU,
 * GRU-FR-HFOJ, GRU-FR-VNOS).
 */

import { minutesLabel } from "../../state/graduation/currentTurn";
import { decisionTurnLabel } from "./escalationsLog";

/** GRU-FR-LKDU / GRU-FR-HFOJ: the turn, the pass, and the age of an entry. */
export function entryMeta(entry: { turnKind: string; pass: number; at: string }, nowMs: number): string {
  const at = Date.parse(entry.at);
  const parts = [decisionTurnLabel(entry.turnKind), `pass ${entry.pass}`];
  if (!Number.isNaN(at)) {
    const span = minutesLabel(at, nowMs);
    parts.push(span === "under 1 min" ? "just now" : `${span} ago`);
  }
  return parts.join(" · ");
}

export function count(n: number, one: string, many: string): string {
  return n === 1 ? `1 ${one}` : `${n} ${many}`;
}

/** GRU-FR-VNOS: a refusal, on the row of its entry. */
export function RowRefusal({ text, testId }: { text: string | undefined; testId: string }) {
  if (!text) return null;
  return (
    <p className="run-entry__refusal" role="alert" data-testid={testId}>
      {text}
    </p>
  );
}
