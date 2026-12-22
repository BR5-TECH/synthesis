/**
 * The head of the log window: the run, its phase, and the facts of the pass
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-OMZA), and
 * the search with its filter (GLW-FR-IMKM, GLW-FR-KBZE, GLW-FR-DIBR).
 */

import { runTitle } from "../../state/graduation";
import { passPhaseFacts, type LogScopeEntry } from "../../state/graduation/logScopes";
import type { ProgressStage } from "../../state/runProgress";
import type { AgenticVendorId, GraduationLogRowFilter, GraduationRun } from "../../types";
import { vendorName } from "../GraduationStageClis";
import { Icon } from "../icons";
import { shortClockOf } from "./logRows";

/** GLW-FR-OMZA: the facts that are known, in one line. */
function factsOf(run: GraduationRun, phaseId: string, entry: LogScopeEntry | null): string[] {
  const facts: string[] = [];
  const pass = entry?.pass ?? null;
  const at = pass === null ? null : passPhaseFacts(run, phaseId, pass, 0);
  // The run names an agent only for the turn that goes on.
  if (at?.live && run.liveTurn) {
    const { backend } = run.liveTurn;
    facts.push(
      backend.kind === "cli" ? vendorName(backend.vendor as AgenticVendorId) : backend.name,
    );
  }
  if (pass !== null) {
    const limit = run.checkpoint?.passLimit ?? 0;
    facts.push(limit >= pass ? `pass ${pass} of ${limit}` : `pass ${pass}`);
  }
  const started = shortClockOf(at?.startedAt ?? "");
  if (started) facts.push(`started ${started}`);
  return facts;
}

export function WindowHead({
  run,
  stage,
  entry,
  live,
  onClose,
}: {
  run: GraduationRun;
  stage: ProgressStage;
  entry: LogScopeEntry | null;
  live: boolean;
  onClose: () => void;
}) {
  const facts = factsOf(run, stage.id, entry);
  return (
    <div className="modal__head glw__head">
      <h2 className="modal__title glw__title" data-testid="glw-title">
        <span className="glw__run">{runTitle(run)}</span>{" "}
        <span className="badge">
          {live && <span className="dot dot--live glw__badge-dot" aria-hidden="true" />}
          {stage.label}
        </span>
      </h2>
      {facts.length > 0 && (
        <span className="t-meta glw__facts" data-testid="glw-facts">
          {facts.join(" · ")}
        </span>
      )}
      <button type="button" className="icon-btn" aria-label="Close" onClick={onClose}>
        <Icon.X size={14} />
      </button>
    </div>
  );
}

const FILTERS: Array<{ id: GraduationLogRowFilter; label: string }> = [
  { id: "all", label: "All" },
  { id: "messages", label: "Messages" },
  { id: "calls", label: "Calls" },
  { id: "problems", label: "Problems" },
];

export function WindowControls({
  query,
  onQuery,
  matches,
  filter,
  onFilter,
}: {
  query: string;
  onQuery: (query: string) => void;
  /** GLW-FR-KBZE: the count of the whole scope, or null where none is asked. */
  matches: number | null;
  filter: GraduationLogRowFilter;
  onFilter: (filter: GraduationLogRowFilter) => void;
}) {
  return (
    <div className="glw__controls">
      <label className="search-input glw__search">
        <Icon.Search size={14} aria-hidden="true" />
        <input
          type="text"
          role="searchbox"
          aria-label="Search this log"
          placeholder="Search this log"
          value={query}
          onChange={(event) => onQuery(event.target.value)}
          data-testid="glw-search"
        />
      </label>
      {matches !== null && (
        <span className="t-meta" role="status" data-testid="glw-match-count">
          {matches === 1 ? "1 match" : `${matches} matches`}
        </span>
      )}
      <div className="dds-ratio glw__filter" role="group" aria-label="Show">
        {FILTERS.map(({ id, label }) => (
          <button
            key={id}
            type="button"
            className="dds-ratio__option"
            data-active={filter === id}
            aria-pressed={filter === id}
            onClick={() => onFilter(id)}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}
