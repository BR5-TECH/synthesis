/**
 * CRA-FR-ZKUH: a counter that moves when a task or the text of a task
 * changes, whoever changed it: an accepted proposal, its own tab, or an editor.
 */
import { useEffect, useState } from "react";

import { onTaskPromptChanged, onTasksChanged } from "../../../events";

export function useTasksRevision(): number {
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const moved = () => setRevision((n) => n + 1);
    const pending = [onTasksChanged(moved), onTaskPromptChanged(moved)];
    return () => {
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
  }, []);
  return revision;
}
