/**
 * The conflicts ledger of a merge run: the paths that Git could not merge, and
 * where the run stands with each
 * (`../../../specifications/ui/RTL-run-timeline.md` RTL-FR-BOGV, RTL-FR-XUCR).
 */

import { conflictStateLabel, fateByPath, type RunConflict } from "../../state/graduation";
import type { GraduationRun } from "../../types";

export function ConflictsLedger({
  run,
  conflicts,
}: {
  run: GraduationRun;
  conflicts: readonly RunConflict[];
}) {
  const merge = run.merge;
  if (!merge) return null;
  const changed = merge.changedPaths?.length ?? 0;
  const inAll = `${changed} ${changed === 1 ? "path" : "paths"} changed in all`;
  if (conflicts.length === 0) {
    return (
      <p className="t-meta" data-testid="graduation-merge-changed">
        Git settled every path. {inAll}.
      </p>
    );
  }
  const fates = fateByPath(merge);
  const reviewed = conflicts.every((conflict) => conflict.state === "reviewed");
  return (
    <section className="run-ledger" aria-label="Conflicts" data-testid="run-conflicts-ledger">
      <div className="run-ledger__head">
        <h4 className="t-eyebrow">Conflicts</h4>
        <span className="run-ledger__meta">
          {conflicts.length === 1 ? "1 conflict" : `${conflicts.length} conflicts`} · {inAll}
        </span>
      </div>
      <ul className="run-ledger__group">
        {conflicts.map((conflict) => (
          <li
            key={conflict.id}
            className="run-ledger__conflict"
            data-testid={`run-conflict-${conflict.id}`}
          >
            <span className="run-ledger__id t-meta">{conflict.id}</span>
            <span className="run-ledger__path t-meta" title={conflict.path}>
              <bdi>{conflict.path}</bdi>
            </span>
            {conflict.state && (
              <span className="run-ledger__state">
                <span className="run-ledger__dot" data-state={conflict.state} aria-hidden="true" />
                {conflictStateLabel(conflict.state)}
              </span>
            )}
            <span className="run-ledger__fate">{fates[conflict.path]}</span>
          </li>
        ))}
      </ul>
      {!reviewed && (
        <p className="run-ledger__foot">The agent reports these states until a review is ready.</p>
      )}
    </section>
  );
}
