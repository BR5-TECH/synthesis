/**
 * The options of the Changes panel's target-branch picker (CHG-FR-05), and
 * whether they could be read (CHG-FR-HQLW).
 *
 * The list is read when Branch mode is entered, because Uncommitted mode shows
 * no picker. A list that cannot be read is a state of its own, so the picker
 * shows the failure in place of an empty list.
 */
import { useEffect, useState } from "react";
import * as api from "../../api";
import { logWarn } from "../../logging";
import type { BranchOption, ChangesMode } from "../../types";

export function useComparisonBranches(mode: ChangesMode, restored: boolean) {
  const [branches, setBranches] = useState<BranchOption[]>([]);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (mode !== "branch" || !restored) return;
    let cancelled = false;
    void api
      .listComparisonBranches()
      .then((list) => {
        if (cancelled) return;
        setBranches(list);
        setFailed(false);
      })
      .catch((error) => {
        logWarn(["frontend"], "comparison branches could not be listed", {
          error: String(error),
        });
        if (cancelled) return;
        setBranches([]);
        setFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [mode, restored]);

  return { branches, branchesFailed: failed };
}
