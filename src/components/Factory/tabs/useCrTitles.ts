/**
 * The titles of the change requests of some tasks (`CRA-change-request-approval.md`
 * CRA-FR-OHWR, `BTD-batch-decision.md` BTD-FR-LYVK): a draft's name, or an
 * OpenSpec change's name. Each is read once for each change request.
 */
import { useEffect, useState } from "react";

import { logWarn } from "../../../logging";
import type { FactoryItem } from "../../../types";
import { readChangeRequest } from "./CrDocument";

export function useCrTitles(tasks: readonly FactoryItem[]): Map<string, string> {
  const [titles, setTitles] = useState(new Map<string, string>());
  const key = tasks.map((t) => `${t.itemId}=${JSON.stringify(t.changeRequest)}`).join("|");
  useEffect(() => {
    let live = true;
    for (const task of tasks) {
      const ref = task.changeRequest;
      if (!ref) continue;
      if (ref.kind === "openspec") {
        setTitles((m) => new Map(m).set(task.itemId, ref.change));
        continue;
      }
      void Promise.resolve()
        .then(() => readChangeRequest(ref))
        .then(
          (read) => live && setTitles((m) => new Map(m).set(task.itemId, read.title)),
          () => logWarn(["frontend"], "change request title read failed", { itemId: task.itemId }),
        );
    }
    return () => {
      live = false;
    };
    // The key names the tasks and their change requests.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return titles;
}
