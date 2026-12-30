/**
 * The two controls of an agent turn (`CTA-comment-agent-turns.md`
 * CTA-FR-LKPL): **Stop** on a pending contribution and **Retry** on a failed
 * one. Each is an icon button, and each surface draws these two, so the
 * controls look and behave the same everywhere.
 */
import { Icon } from "../icons";

const CLASS = "btn btn--default btn--icon-sm turn-control";

export function StopTurnButton({ testId, onStop }: { testId: string; onStop: () => void }) {
  return (
    <button type="button" className={CLASS} aria-label="Stop" title="Stop" data-testid={testId} onClick={onStop}>
      <Icon.Stop size={11} />
    </button>
  );
}

export function RetryTurnButton({ busy, onRetry }: { busy: boolean; onRetry: () => void }) {
  return (
    <button
      type="button"
      className={CLASS}
      aria-label="Retry"
      title="Retry"
      data-testid="comment-failed-retry"
      /* CTA-FR-ESNJ: `aria-disabled` and not `disabled`, so the control keeps
         the focus while one dispatch is in flight. The hook holds the guarantee
         of one turn for one activation. */
      aria-disabled={busy}
      onClick={() => {
        if (!busy) onRetry();
      }}
    >
      <Icon.Refresh size={12} />
    </button>
  );
}
