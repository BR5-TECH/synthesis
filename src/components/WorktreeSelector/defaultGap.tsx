/**
 * The default-branch pieces of a worktree selector row
 * (`../../../specifications/ui/WTS-worktree-selector.md` WTS-FR-TCYJ,
 * WTS-FR-HHRF, WTS-FR-PNTV, WTS-FR-SZBA).
 */
import type { DefaultBranchGap } from "../../types";

/** WTS-FR-TCYJ: the `<default> +N` marker, or nothing at zero or with no gap. */
export function GapMarker({ gap }: { gap?: DefaultBranchGap }) {
  if (!gap || gap.behind <= 0) return null;
  return (
    <span
      className="wt-select__gap"
      data-testid="worktree-default-gap"
      title={`${gap.defaultRef} has ${gap.behind} commit${gap.behind === 1 ? "" : "s"} this branch does not have`}
    >
      {gap.defaultBranch} +{gap.behind}
    </span>
  );
}

export interface RowUpdateActionProps {
  gap?: DefaultBranchGap;
  /** WTS-FR-HHRF: a missing worktree offers no update. */
  isMissing: boolean;
  /** WTS-FR-SZBA: the live run that updates this row's branch, if one does. */
  runId?: string;
  /** WTS-FR-PNTV: a transfer runs, so the button is not activatable. */
  transferRunning: boolean;
  onUpdate: () => void;
  onOpenRun: (runId: string) => void;
}

/**
 * WTS-FR-HHRF / WTS-FR-PNTV / WTS-FR-SZBA: the row's own update control. It is
 * a sibling of the row's button, never inside it, so activating it does not
 * activate the row, and it follows the row in the tab order.
 */
export function RowUpdateAction({
  gap,
  isMissing,
  runId,
  transferRunning,
  onUpdate,
  onOpenRun,
}: RowUpdateActionProps) {
  if (!gap || isMissing) return null;
  if (runId) {
    return (
      <button
        type="button"
        className="btn btn--ghost btn--sm wt-select__update"
        data-testid="worktree-update-running"
        onClick={() => onOpenRun(runId)}
      >
        Updating from {gap.defaultBranch}…
      </button>
    );
  }
  if (gap.behind <= 0) return null;
  return (
    <button
      type="button"
      className="btn btn--default btn--sm wt-select__update"
      data-testid="worktree-update-from-main"
      disabled={transferRunning}
      onClick={onUpdate}
    >
      Update from {gap.defaultBranch}
    </button>
  );
}
