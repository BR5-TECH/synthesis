/**
 * The assistance line of a run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-PWAT,
 * GRU-FR-FUXL): why the run waits, the attempts used, the last agent action,
 * and, where no agent acts, why. Each part is words, never colour alone.
 */

import {
  attemptsWords,
  holdsOpenPullRequest,
  lastActionWords,
  noAgentWords,
  waitReasonWords,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";

/** When the action happened, as a local date and time. */
function happenedAt(iso: string): string {
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? iso : at.toLocaleString();
}

export function AssistanceLine({ run }: { run: GraduationRun }) {
  const assist = run.assist;
  if (!assist || (run.state !== "waiting" && !holdsOpenPullRequest(run))) return null;
  const parts = [
    assist.waitReason ? waitReasonWords(assist.waitReason) : null,
    assist.attemptLimit > 0
      ? attemptsWords(assist.attemptsUsed, assist.attemptLimit)
      : null,
  ].filter((part): part is string => part !== null);
  const noAgent = noAgentWords(assist.mode);
  const last = assist.lastAction;
  return (
    <div className="graduation__assist" role="status" data-testid="graduation-assistance">
      {parts.length > 0 && (
        <p className="graduation__outcome">Assisted work: {parts.join(" · ")}</p>
      )}
      {last && (
        <p className="t-meta" data-testid="graduation-assistance-last">
          Last action: {lastActionWords(last.kind)},{" "}
          <time dateTime={last.at}>{happenedAt(last.at)}</time>.
        </p>
      )}
      {noAgent && (
        <p className="t-meta" data-testid="graduation-assistance-off">
          {noAgent}
        </p>
      )}
    </div>
  );
}
