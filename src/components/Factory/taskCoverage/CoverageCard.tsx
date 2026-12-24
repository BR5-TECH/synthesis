/**
 * The coverage card of a feature (`TCC-task-coverage-card.md`): the result of
 * the task coverage check, its gaps, and the action that asks for a check. The
 * result is advice, so the card holds no approval and disables nothing.
 */
import { useState, type KeyboardEvent } from "react";

import * as api from "../../../api";
import { logInfo } from "../../../logging";
import type { TaskCoverage } from "../../../types";
import { formatRelative } from "../../ProjectPicker";
import { useFactoryLoad } from "../useFactoryLoad";
import { coverageBadge, coverageCount, coverageNotes, coverageRows, FIRST_GAPS, isGap, sourceName, stateWords } from "./coverageModel";

/** TCC-FR-CAHA: the result of one feature, null where it has none, and undefined before the first answer. */
export function useFeatureCoverage(featureId: string): TaskCoverage | null | undefined {
  const all = useFactoryLoad("task_coverage", api.loadTaskCoverage, { enabled: true, events: ["factory"] });
  return all.data ? (all.data.find((r) => r.featureId === featureId) ?? null) : undefined;
}

/** TCC-FR-XISE: a plain key of the card is no key of the list or the view around it. */
const keepKey = (e: KeyboardEvent) => {
  if (e.key.length === 1) e.stopPropagation();
};

export function CoverageCard({
  featureId,
  result,
  hasChangeRequests,
  agent,
  onCheck,
}: {
  featureId: string;
  result: TaskCoverage | null | undefined;
  /** TCC-FR-FGIJ: a feature with nothing to compare shows no card. */
  hasChangeRequests: boolean;
  agent: string;
  onCheck: () => void;
}) {
  const [all, setAll] = useState(false);
  if (result === undefined || (result === null && !hasChangeRequests)) return null;
  const rows = result ? coverageRows(result) : [];
  const gaps = rows.filter(isGap);
  const shown = all ? rows : gaps.slice(0, FIRST_GAPS);
  const more = all ? 0 : gaps.length - shown.length;
  const badge = result ? coverageBadge(result) : null;
  return (
    <section className="fac-cov" aria-label="Task coverage" data-testid="coverage-card" onKeyDown={keepKey}>
      <p className="fac-cov__head">
        <span className="fac-cov__name">Task coverage</span>
        {result && (
          <time className="fac-cov__at" dateTime={result.at} title={`Checked by @${result.agent}`}>
            {formatRelative(result.at)}
          </time>
        )}
      </p>
      {result && badge ? (
        <>
          <p className="fac-cov__badges">
            <span className={`badge badge--${badge.tone}`}>{badge.words}</span>
            {result.old && <span className="badge">old</span>}
          </p>
          {result.old && <p className="fac-cov__line">The ticket or a change request changed after this check.</p>}
          {rows.length > 0 && <p className="fac-cov__line">{coverageCount(result)}</p>}
          {shown.length > 0 && (
            <ul className="fac-cov__rows">
              {shown.map((row) => (
                <li key={row.key} className="fac-cov__row" data-state={row.answer.state}>
                  <span className="fac-cov__title">
                    {row.id && <span className="fac-cov__id">{row.id}</span>} {row.title}
                  </span>
                  <span className="fac-cov__state">
                    {stateWords(row.answer)}
                    {row.answer.missing && `: ${row.answer.missing}`}
                  </span>
                  {all && row.answer.sources.length > 0 && (
                    <span className="fac-cov__source">
                      {row.answer.sources.map((id) => sourceName(result, id)).join(", ")}: “{row.answer.evidence}”
                    </span>
                  )}
                </li>
              ))}
            </ul>
          )}
          {more > 0 && (
            <p className="fac-cov__line">
              and {more} more {more === 1 ? "gap" : "gaps"}
            </p>
          )}
          {coverageNotes(result).map((note) => (
            <p key={note} className="fac-cov__line">
              {note}
            </p>
          ))}
        </>
      ) : (
        <p className="fac-cov__line">Not checked</p>
      )}
      <div className="fac-cov__actions">
        {rows.length > Math.min(gaps.length, FIRST_GAPS) && (
          <button type="button" className="btn btn--ghost btn--sm" aria-pressed={all} onClick={() => setAll((on) => !on)}>
            {all ? "Show gaps only" : "Show all"}
          </button>
        )}
        <button
          type="button"
          className="btn btn--default btn--sm fac-cov__check"
          title={`${result ? "Check again" : "Check"} with @${agent}…`}
          onClick={() => {
            logInfo(["frontend"], "task coverage check asked", { featureId, again: result !== null });
            onCheck();
          }}
        >
          <span className="fac-cov__check-label">
            {result ? "Check again" : "Check"} with @{agent}…
          </span>
        </button>
      </div>
    </section>
  );
}
