/**
 * CRA-FR-ZKUH: a counter that moves when a draft or the text of a draft
 * changes, whoever changed it: an accepted proposal, its own tab, or an editor.
 */
import { useEffect, useState } from "react";

import { onDraftPromptChanged, onDraftsChanged } from "../../../events";

export function useDraftsRevision(): number {
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const moved = () => setRevision((n) => n + 1);
    const pending = [onDraftsChanged(moved), onDraftPromptChanged(moved)];
    return () => {
      pending.forEach((p) => void p.then((un) => un()).catch(() => {}));
    };
  }, []);
  return revision;
}
