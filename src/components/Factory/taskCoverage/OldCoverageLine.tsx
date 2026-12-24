/**
 * The line of the Dashboard that names the features whose coverage check is old
 * (`TCC-task-coverage-card.md` TCC-FR-PNFF, TCC-FR-BDGU). It is a reminder and
 * blocks nothing.
 */
import { logDebug } from "../../../logging";
import type { TaskCoverage } from "../../../types";

/** TCC-FR-PNFF: the most features that the line names. */
const NAMED = 3;

export function OldCoverageLine({
  results,
  nameOf,
  keep,
  onOpen,
}: {
  results: readonly TaskCoverage[] | null;
  nameOf: (featureId: string) => string;
  /** TCC-FR-BDGU: the features of the selected component. */
  keep: (featureId: string) => boolean;
  onOpen: (featureId: string) => void;
}) {
  const old = (results ?? []).filter((r) => r.old && keep(r.featureId));
  if (old.length === 0) return null;
  const named = old.slice(0, NAMED);
  return (
    <p className="fac-cov-line" data-testid="coverage-old-line">
      <span>Task coverage is old:</span>
      {named.map((r, i) => (
        <span key={r.featureId}>
          <button
            type="button"
            className="fac-cov-line__name"
            onClick={() => {
              logDebug(["frontend"], "feature opened from the coverage line", { featureId: r.featureId });
              onOpen(r.featureId);
            }}
          >
            {nameOf(r.featureId)}
          </button>
          {i < named.length - 1 && ","}
        </span>
      ))}
      {old.length > NAMED && <span>and {old.length - NAMED} more</span>}
    </p>
  );
}
