/**
 * The live pull runs whose source is the default branch, by the branch they
 * update (`specifications/ui/UFM-update-from-main.md` UFM-FR-HQAM,
 * `specifications/ui/WTS-worktree-selector.md` WTS-FR-SZBA).
 */
import { useEffect, useState } from "react";

import * as api from "../api";
import { coalescedRun } from "../coalescedRun";
import { onGraduationRunChanged } from "../events";
import { logDebug } from "../logging";
import { errorCode } from "./updateFromMain";
import { isTerminalRun, type GraduationRun } from "../types/graduation";

/** Branch name → id of the live run that updates it from the default branch. */
export type UpdateRuns = ReadonlyMap<string, string>;

/** UFM-FR-HQAM: the live update runs among `runs`, by branch. */
export function liveUpdateRuns(runs: readonly GraduationRun[]): UpdateRuns {
  const byBranch = new Map<string, string>();
  for (const run of runs) {
    const pull = run.merge?.pull;
    if (!pull || pull.source !== "default_branch" || isTerminalRun(run.state)) continue;
    byBranch.set(pull.branch, run.id);
  }
  return byBranch;
}

const EMPTY: UpdateRuns = new Map();

/**
 * UFM-FR-HQAM / WTS-FR-SZBA: read the live update runs, and read them again
 * when any run changes or `refreshKey` changes. `enabled` false reads nothing.
 */
export function useLiveUpdateRuns(enabled: boolean, refreshKey: unknown = null): UpdateRuns {
  const [runs, setRuns] = useState<UpdateRuns>(EMPTY);
  useEffect(() => {
    if (!enabled) {
      setRuns(EMPTY);
      return;
    }
    let live = true;
    const runner = coalescedRun(async () => {
      try {
        const queue = await api.listGraduationQueue();
        if (live) setRuns(liveUpdateRuns(queue.runs));
      } catch (e) {
        logDebug(["frontend"], "update runs unavailable", { error: errorCode(e) });
      }
    });
    runner.run();
    let unlisten: (() => void) | undefined;
    void onGraduationRunChanged(() => runner.run())
      .then((fn) => {
        if (!live) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      live = false;
      runner.dispose();
      unlisten?.();
    };
  }, [enabled, refreshKey]);
  return runs;
}
