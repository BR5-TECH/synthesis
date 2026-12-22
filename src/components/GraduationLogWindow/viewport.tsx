/**
 * What stands where the activity would be
 * (`../../../specifications/ui/GLW-graduation-log-window.md` GLW-FR-NMOD,
 * GLW-FR-NYQF, GLW-FR-OATU, GLW-FR-VJNK).
 *
 * The five states are rendered distinctly, none as any of the others, and none
 * of them says that the run produced no output.
 */

import type { GraduationLogFailure } from "../../types";
import type { LogScopeState } from "./useLogScope";

export function LoadingState() {
  return (
    <p className="glw__state" data-testid="glw-loading" role="status">
      Reading the agent activity…
    </p>
  );
}

/**
 * GLW-FR-NYQF: an empty entry states that this entry holds no agent activity.
 * It never says that the run produced no output, and it names no other stream.
 */
export function EmptyState({ entryLabel }: { entryLabel: string }) {
  return (
    <p className="glw__state" data-testid="glw-empty">
      {entryLabel} holds no agent activity yet.
    </p>
  );
}

/**
 * GLW-FR-VJNK: the stream could not be read whole. It names the typed read
 * failure and the sequence the read got as far as, and it says the run itself
 * is unaffected.
 */
export function UnavailableState({
  failure,
  message,
}: {
  failure: GraduationLogFailure | null;
  message?: string | null;
}) {
  return (
    <div className="glw__state glw__state--warning" data-testid="glw-unavailable" role="alert">
      <p>The agent activity could not be read whole. The run itself is unaffected.</p>
      {failure && (
        <p className="t-meta">
          {failure.code} · {failure.stream}
          {typeof failure.stoppedSequence === "number"
            ? ` · read as far as sequence ${failure.stoppedSequence}`
            : ""}
        </p>
      )}
      {message && <p className="t-meta">{message}</p>}
    </div>
  );
}

/**
 * GLW-FR-OATU: a write of the stream failed. It names the typed failure, says
 * the run is interrupted and that Continue retries the writes, and it offers no
 * control that acts on the run.
 */
export function PersistenceFailureState({
  failure,
}: {
  failure: GraduationLogFailure | null;
}) {
  return (
    <div
      className="glw__state glw__state--warning"
      data-testid="glw-persistence-failed"
      role="alert"
    >
      <p>The log could not be written and the run stopped.</p>
      {failure && (
        <p className="t-meta">
          {failure.code} · {failure.stream}
        </p>
      )}
      <p className="t-meta">The run is interrupted. Continue retries the writes.</p>
    </div>
  );
}

/** GLW-FR-NMOD: a search matched nothing. It is not an empty entry. */
export function NoMatchState({ query }: { query: string }) {
  return (
    <p className="glw__state" data-testid="glw-no-match">
      No row of this entry matches “{query}”.
    </p>
  );
}

/** GLW-FR-DIBR: the filter keeps no row of this entry. It is not an empty entry. */
export function NoFilteredRowState() {
  return (
    <p className="glw__state" data-testid="glw-none-filtered">
      No row of this entry is of this kind.
    </p>
  );
}

/** GLW-FR-UAXV: every row of the entry is one that is hidden. */
export function ProtocolOnlyState({ entryLabel }: { entryLabel: string }) {
  return (
    <p className="glw__state" data-testid="glw-protocol-only">
      {entryLabel} holds protocol events alone.
    </p>
  );
}

/** GLW-FR-NMOD: what stands in place of the rows, or null where rows are shown. */
export function ViewportState({
  entryLabel,
  query,
  narrowed,
  state,
  onRetry,
}: {
  entryLabel: string;
  query: string;
  /** Whether a filter keeps some rows out. */
  narrowed: boolean;
  state: LogScopeState;
  onRetry: () => void;
}) {
  if (state.loading && state.rows.length === 0) return <LoadingState />;
  if (state.readError) {
    return (
      <>
        <UnavailableState failure={null} message={state.readError} />
        <button type="button" className="btn btn--ghost btn--sm" onClick={onRetry}>
          Try again
        </button>
      </>
    );
  }
  if (state.status === "persistence_failed") {
    return <PersistenceFailureState failure={state.failure} />;
  }
  if (state.status === "unavailable") return <UnavailableState failure={state.failure} />;
  if (state.search === "search_no_match") return <NoMatchState query={query} />;
  if (state.rows.length > 0) return null;
  if (state.status !== "available") return <EmptyState entryLabel={entryLabel} />;
  return narrowed ? <NoFilteredRowState /> : <ProtocolOnlyState entryLabel={entryLabel} />;
}
