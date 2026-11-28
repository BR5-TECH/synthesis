/**
 * One line that says a read failed, with a **Retry** control that reads again
 * (for example `CMT-comments.md` CMT-FR-ESNG, CMT-FR-ZZSU,
 * `ACT-action-control.md` ACT-FR-KWTE, `SET-project-settings.md` SET-FR-XEAU).
 *
 * It stands where the surface would show its content or its empty state, so a
 * failed read never looks like an empty one. It uses the failure text and the
 * small Retry button that the other failure lines of the shell use.
 */
export function LoadFailureLine({
  line,
  onRetry,
  testId,
}: {
  /** The sentence that says what could not be read. */
  line: string;
  onRetry: () => void;
  testId?: string;
}) {
  return (
    <div className="load-failure" role="alert" data-testid={testId}>
      <span className="picker-error load-failure__line">✗ {line}</span>
      <button type="button" className="btn btn--ghost btn--sm" onClick={onRetry}>
        Retry
      </button>
    </div>
  );
}
