/**
 * The **Update from main** control of the top chrome
 * (`../../specifications/ui/UFM-update-from-main.md` UFM-FR-FPQD .. UFM-FR-HQAM).
 *
 * It is present only while the active branch stands behind the remote default
 * branch, or while a run updates it. Its label is the count, `main +12`, and it
 * is the label of an action, not a badge (NTF-FR-22).
 */
import { useCallback, useEffect, useState } from "react";

import * as api from "../api";
import { onBranchesChanged, onWorktreeContextChanged } from "../events";
import { useGitTransfer } from "../hooks/useGitTransfer";
import { logDebug } from "../logging";
import { errorCode } from "../state/updateFromMain";
import { useLiveUpdateRuns } from "../state/updateRuns";
import type { WorktreeEntry } from "../types";
import { Icon } from "./icons";

export interface UpdateFromMainControlProps {
  /** WTS-FR-02: the control exists only inside a Git repository. */
  inRepository: boolean;
  /** UFM-FR-VOAM: open the update from main window for this worktree. */
  onOpen: (worktreePath: string) => void;
  /** UFM-FR-HQAM: open the run that updates the branch. */
  onOpenRun: (runId: string) => void;
}

export function UpdateFromMainControl({
  inRepository,
  onOpen,
  onOpenRun,
}: UpdateFromMainControlProps) {
  const transfer = useGitTransfer();
  const [entry, setEntry] = useState<WorktreeEntry | null>(null);

  // UFM-FR-HKPL: the count is read from local refs, and read again when the
  // checkout or the branch set may have moved, and when a transfer ends.
  const read = useCallback(async () => {
    try {
      setEntry(await api.getActiveWorktree());
    } catch (e) {
      logDebug(["frontend"], "update from main count unavailable", { error: errorCode(e) });
      setEntry(null);
    }
  }, []);

  useEffect(() => {
    if (!inRepository) {
      setEntry(null);
      return;
    }
    void read();
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const keep = (fn: () => void) => {
      if (disposed) fn();
      else unlisteners.push(fn);
    };
    void onWorktreeContextChanged(() => void read()).then(keep).catch(() => undefined);
    void onBranchesChanged(() => void read()).then(keep).catch(() => undefined);
    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  }, [inRepository, read]);

  useEffect(() => {
    if (inRepository && !transfer.running) void read();
  }, [inRepository, transfer.running, read]);

  const runs = useLiveUpdateRuns(inRepository, transfer.running);

  const gap = entry?.defaultGap;
  const branch = entry?.branch;
  const runId = branch ? runs.get(branch) : undefined;
  // UFM-FR-QCSR: present only while the branch is behind, or a run updates it.
  if (!inRepository || !entry || !gap || !branch) return null;
  if (!runId && gap.behind <= 0) return null;

  const busy = transfer.operation === "update" && transfer.updatingWorktree === entry.path;

  if (runId) {
    return (
      <button
        type="button"
        className="btn btn--ghost btn--sm update-main"
        data-testid="update-from-main-control"
        data-state="updating"
        title={`A run is updating ${branch} from ${gap.defaultBranch}. Open it in Runs.`}
        onClick={() => onOpenRun(runId)}
      >
        <Icon.GitPull size={13} />
        <span>Updating from {gap.defaultBranch}…</span>
      </button>
    );
  }

  const label = `${gap.defaultRef} has ${gap.behind} commit${gap.behind === 1 ? "" : "s"} that ${branch} does not have. Update from ${gap.defaultBranch}…`;
  return (
    <button
      type="button"
      className="btn btn--ghost btn--sm update-main"
      data-testid="update-from-main-control"
      data-state={busy ? "busy" : "ready"}
      aria-label={label}
      aria-busy={busy || undefined}
      title={label}
      // UFM-FR-ZTWU: no activation while any transfer runs.
      disabled={transfer.running}
      onClick={() => onOpen(entry.path)}
    >
      <Icon.GitPull size={13} />
      <span className="update-main__count">
        {gap.defaultBranch} +{gap.behind}
      </span>
    </button>
  );
}
