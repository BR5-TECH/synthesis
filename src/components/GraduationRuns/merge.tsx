/**
 * What a merge run's region says that a draft run's does not
 * (`../../../specifications/ui/GRU-graduation-runs.md` GRU-FR-NWEC,
 * GRU-FR-JRMA, and
 * `../../../specifications/ui/GEA-graduation-escalation-answering.md`
 * GEA-FR-WQZH).
 *
 * Three small parts: the publication choice the run holds, the line that says
 * the merge restarted, and — once the run is `completed` — the result that
 * landed. The conflicts stand in the conflicts
 * ledger (`conflictsLedger.tsx`). Every text here is read text: a path
 * opens nothing, and the author's commit message renders as escaped text
 * (GRU-FR-MRPE).
 */

import {
  fateByPath,
  mergeRestartSentence,
  mergeResultSentence,
  publicationSentence,
  pullStrategySentence,
  shortCommit,
} from "../../state/graduation";
import type { GraduationRun } from "../../types";
import { PathListSection } from "./changeSet";

/** GRU-FR-NWEC: the publication choice the run holds. */
export function MergePublication({
  run,
  testId = "graduation-merge-publication",
}: {
  run: GraduationRun;
  testId?: string;
}) {
  const merge = run.merge;
  if (!merge) return null;
  // GRU-FR-PRNW: a pull run states its strategy in place of the publication.
  const strategy = pullStrategySentence(run);
  if (strategy) {
    return (
      <p className="t-meta graduation__merge-publication" data-testid={testId}>
        Strategy: {strategy}
      </p>
    );
  }
  const publication = merge.publication;
  return (
    <p
      className="t-meta graduation__merge-publication"
      data-testid={testId}
    >
      Publication: {publicationSentence(publication)}
      {publication.kind === "commit" && (
        <>
          {" "}
          Message: <q>{publication.message}</q>
        </>
      )}
    </p>
  );
}

/** GRU-FR-SUVY: a branch moved, and the merge restarted on its new commits. */
export function MergeRestartLine({ run }: { run: GraduationRun }) {
  const sentence = mergeRestartSentence(run);
  if (!sentence) return null;
  return (
    <p
      className="t-meta graduation__merge-publication"
      role="status"
      data-testid="graduation-merge-restart"
    >
      {sentence}
    </p>
  );
}

/**
 * GRU-FR-JRMA: what landed. A merge run that is not `completed` renders none.
 * The commit is named in short form with the whole id in accessible semantics.
 */
export function MergeResult({ run }: { run: GraduationRun }) {
  const merge = run.merge;
  const sentence = mergeResultSentence(run);
  if (!merge?.result || !sentence) return null;
  const commit = merge.result.published === "commit" ? merge.result.commit : null;
  const merged = merge.result.mergedPaths ?? [];
  return (
    <section className="graduation__merge-result" data-testid="graduation-merge-result">
      <p className="graduation__outcome">
        {sentence}
        {commit && (
          <>
            {" "}
            Commit{" "}
            <code
              data-testid="graduation-merge-commit"
              title={commit}
              aria-label={`Commit ${commit}`}
            >
              {shortCommit(commit)}
            </code>
            .
          </>
        )}
      </p>
      {merged.length > 0 && (
        <PathListSection
          key={`merged-${run.id}`}
          label="Merged"
          paths={merged}
          testId="graduation-merged"
        />
      )}
    </section>
  );
}

/**
 * GEA-FR-WQZH: what a merge run's escalation additionally names — the
 * unresolved paths and the publication choice, both read from the run.
 */
export function MergeEscalationContext({ run }: { run: GraduationRun }) {
  const merge = run.merge;
  if (!merge) return null;
  const unresolved = merge.unresolvedPaths ?? [];
  return (
    <div className="graduation__merge-context" data-testid="graduation-merge-context">
      {unresolved.length > 0 && (
        <PathListSection
          key={`escalation-unresolved-${run.id}`}
          label="Paths the merge asks about"
          paths={unresolved}
          annotations={fateByPath(merge)}
          startsOpen
          testId="graduation-escalation-paths"
        />
      )}
      <MergePublication run={run} testId="graduation-escalation-publication" />
    </div>
  );
}
