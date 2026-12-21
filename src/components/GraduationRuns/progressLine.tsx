/**
 * The progress line of the selected run
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-NPQY,
 * GRU-FR-YMMF, GRU-FR-SOIJ; `../../../specifications/ui/RSG-run-steering.md`
 * RSG-FR-WBCO).
 *
 * While the run's current turn works, the line shows what the agent does now:
 * the `now` line of its newest milestone snapshot, or its newest `message`
 * summary where that is newer, so the author sees the work also where the
 * agent keeps no steps. It stands in the run timeline, at the step that is
 * active (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-BEPU), and
 * under the stage row of a PR summary run. A step of the git branch exchange that is
 * newer than every `message` shows in its place. It adds no control.
 */

import { readGraduationLogs } from "../../api/streams";
import {
  EXCHANGE_KIND,
  MESSAGE_KIND,
  MILESTONE_KIND,
  nowOfSnapshot,
  turnHasEnded,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { TurnReadUnavailable, useTurnRead } from "./useTurnRead";

/**
 * GRU-FR-YMMF, RSG-FR-WBCO: the summary of the newest `message` or `exchange`
 * record of one turn, or "" where the turn holds neither yet. One read of both
 * kinds with a limit of one gives the newer of the two.
 */
async function readNewestText(
  runId: string,
  phaseId: string,
  pass: number,
  kinds: string[],
): Promise<{ kind: string; summary: string } | null> {
  const page = await readGraduationLogs({
    runId,
    phaseId,
    pass: { kind: "pass", pass },
    stream: "activity",
    cursor: null,
    limit: 1,
    kinds,
  });
  // GRU-FR-YMMF: a page that says the stream could not be read is a failed
  // read, so the line stays as it was rather than going away.
  if (page.status === "unavailable" || page.status === "persistence_failed") {
    throw new TurnReadUnavailable(page.status);
  }
  const newest = page.entries[page.entries.length - 1]?.record as
    | { kind?: unknown; summary?: unknown }
    | undefined;
  if (typeof newest?.summary !== "string") return null;
  return { kind: typeof newest.kind === "string" ? newest.kind : "", summary: newest.summary };
}

/**
 * GRU-FR-NPQY, GRU-FR-YMMF: the newer by `sequence` of the `now` of the newest
 * milestone snapshot and the newest `message` or `exchange` summary. Where the
 * newest of the three kinds is a snapshot with no `now`, the newest message
 * is the line.
 */
async function readNewestMessage(runId: string, phaseId: string, pass: number): Promise<string> {
  const newest = await readNewestText(runId, phaseId, pass, [
    MESSAGE_KIND,
    EXCHANGE_KIND,
    MILESTONE_KIND,
  ]);
  if (newest === null) return "";
  if (newest.kind !== MILESTONE_KIND) return newest.summary.trim();
  const now = nowOfSnapshot(newest.summary);
  if (now !== null) return now.trim();
  const message = await readNewestText(runId, phaseId, pass, [MESSAGE_KIND, EXCHANGE_KIND]);
  return message?.summary.trim() ?? "";
}

function sameText(a: string, b: string): boolean {
  return a === b;
}

/**
 * GRU-FR-NPQY: the text of the progress line, or null. A turn that has ended
 * has none, and reads nothing.
 */
export function useProgressText(run: GraduationRun): string | null {
  const text = useTurnRead(
    run,
    readNewestMessage,
    sameText,
    "progress line",
    turnHasEnded(run) ? null : undefined,
  );
  return text || null;
}

/** The line itself, for a host that holds the text. */
export function ProgressText({ text }: { text: string | null }) {
  // GRU-FR-NPQY: a turn with neither text shows no line.
  if (!text) return null;
  return (
    <p
      className="graduation__progress"
      aria-label="Agent progress"
      data-testid="graduation-progress"
    >
      <span className="graduation__progress-label">Now</span>
      {/* GRU-FR-SOIJ: a model wrote the summary, so it is plain text, cut to
          one line, with the full text as the tooltip. */}
      <span className="graduation__progress-text" title={text}>
        {text}
      </span>
    </p>
  );
}

export function ProgressLine({ run }: { run: GraduationRun }) {
  return <ProgressText text={useProgressText(run)} />;
}
