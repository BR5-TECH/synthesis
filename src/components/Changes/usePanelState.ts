/**
 * The persisted state of the Changes panel: the record of the worktree — the
 * mode, the target branch, the lens, the text search and the collapsed
 * folders — per machine and project-local (CHG-FR-06, CHG-FR-07,
 * PSS-FR-MXLU), and the selected footer action, user-global (CHG-FR-34,
 * GSS-FR-25). A refused save of the action rolls the control back
 * (CHG-FR-JLAI).
 */
import { useEffect, useRef, useState } from "react";
import { logWarn } from "../../logging";
import {
  loadAppPreferences,
  patchAppPreferences,
} from "../../state/appPreferences";
import type { ChangesCommitAction } from "../../types";
import { useChangesPanelRecord } from "./usePanelRecord";

export function useChangesPanelState() {
  // CHG-FR-07: the record of the active worktree.
  const record = useChangesPanelRecord();
  /** CHG-FR-34: the selected action, read on mount from user-global preferences. */
  const [action, setAction] = useState<ChangesCommitAction>("commit");
  /** CHG-FR-JLAI: the save of the last picked action failed. */
  const [actionNotSaved, setActionNotSaved] = useState(false);
  /** CHG-FR-JLAI: the action that the stored record holds, to roll back to. */
  const savedAction = useRef<ChangesCommitAction>("commit");
  /** CHG-FR-JLAI: the newest pick. Only its save decides what stays. */
  const latestPick = useRef(0);
  /**
   * CHG-FR-JLAI: the newest pick whose save landed. A save that lands after a
   * newer one did must not move `savedAction` back to an older choice.
   */
  const appliedPick = useRef(0);

  /**
   * CHG-FR-34: the selected action is user-global, so it is one choice across
   * every project and every worktree. Read on mount; a record that cannot be
   * read leaves the panel on the **Commit** default rather than blocking it.
   */
  useEffect(() => {
    let cancelled = false;
    void loadAppPreferences().then((prefs) => {
      // A pick made before the read landed is the author's choice: it stays.
      if (cancelled || latestPick.current > 0) return;
      const stored = prefs.changesCommitAction ?? "commit";
      savedAction.current = stored;
      setAction(stored);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const selectAction = (next: ChangesCommitAction) => {
    // CHG-FR-35: an unavailable action is still selectable — the selection
    // describes the author's habit rather than what the repository can do at
    // this moment.
    const pick = ++latestPick.current;
    setAction(next);
    setActionNotSaved(false);
    // GSS-FR-20: a whole-record write that carries every other field through.
    patchAppPreferences({ changesCommitAction: next })
      .then(() => {
        if (pick < appliedPick.current) return;
        appliedPick.current = pick;
        savedAction.current = next;
      })
      .catch((error) => {
        logWarn(["frontend"], "changes commit action save failed", {
          action: next,
          error: String(error),
        });
        // A later pick is on screen already: its own save decides what stays.
        if (pick !== latestPick.current) return;
        // CHG-FR-JLAI: back to the action selected before, and say so.
        setAction(savedAction.current);
        setActionNotSaved(true);
      });
  };

  return {
    ...record,
    action,
    actionNotSaved,
    selectAction,
  };
}
