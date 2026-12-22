/**
 * Which pages belong to the selected scope, and how pages merge
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-VRTC,
 * GLW-FR-RQEV).
 *
 * The backend scopes every read. The window still checks what came back, so a
 * page for another run, phase, or scope never reaches the viewport.
 */

import type { LogScopeEntry } from "../../state/graduation/logScopes";
import { scopeOf } from "../../state/graduation/logScopes";
import type {
  GraduationLogPassScope,
  GraduationLogRow,
  GraduationLogStream,
} from "../../types";

/** GLW-FR-FPUX / GLW-FR-HCOI: the one stream whose growth the window acts on. */
export const ACTIVITY_STREAM: GraduationLogStream = "activity";

export interface PageScope {
  runId: string;
  phaseId: string;
  entry: LogScopeEntry | null;
}

/** GLW-FR-VRTC: whether an answer is for the selected run, phase, and scope. */
export function answersFor(
  answer: { runId: string; phaseId: string; scope: GraduationLogPassScope },
  scope: PageScope,
): boolean {
  if (!scope.entry) return false;
  if (answer.runId !== scope.runId || answer.phaseId !== scope.phaseId) return false;
  const wanted = scopeOf(scope.entry);
  if (answer.scope.kind !== wanted.kind) return false;
  return (
    wanted.kind !== "pass" ||
    (answer.scope.kind === "pass" && answer.scope.pass === wanted.pass)
  );
}

/**
 * GLW-FR-RQEV: rows merge in ascending sequence order and never duplicate. Of
 * two readings of one row, the one with the later change stays. Where both are
 * of the same change, the arriving one stays, unless its page is older than what
 * is held (GLW-FR-VRTC).
 */
export function mergeRows(
  held: readonly GraduationLogRow[],
  arriving: readonly GraduationLogRow[],
  replaces = true,
): GraduationLogRow[] {
  if (arriving.length === 0) return held as GraduationLogRow[];
  const bySequence = new Map(held.map((row) => [row.sequence, row]));
  for (const row of arriving) {
    const before = bySequence.get(row.sequence);
    const later = before ? row.updatedSequence - before.updatedSequence : 1;
    if (later > 0 || (later === 0 && replaces)) bySequence.set(row.sequence, row);
  }
  return [...bySequence.values()].sort((a, b) => a.sequence - b.sequence);
}
