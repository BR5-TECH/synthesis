/**
 * The titles of the change requests of some tasks (`CRA-change-request-approval.md`
 * CRA-FR-OHWR, `BTD-batch-decision.md` BTD-FR-LYVK): a draft's name, or an
 * OpenSpec change's name. Each is read once for each change request.
 */
import { useEffect, useState } from "react";

import * as api from "../../../api";
import { logWarn } from "../../../logging";
import type { FactoryItem } from "../../../types";
import { readChangeRequest } from "./CrDocument";
import { useDraftsRevision } from "./useDraftsRevision";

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

/**
 * CRA-FR-RCBB / RMP-FR-NTCR: the names of some drafts, by draft id. Each is
 * read again when a draft changes (CRA-FR-ZKUH).
 */
export function useDraftNames(draftIds: readonly string[]): Map<string, string> {
  const [names, setNames] = useState(new Map<string, string>());
  const key = draftIds.join("|");
  const revision = useDraftsRevision();
  useEffect(() => {
    let live = true;
    for (const id of draftIds) {
      void Promise.resolve()
        .then(() => api.openDraft(id))
        .then(
          (record) => live && setNames((m) => new Map(m).set(id, record.name)),
          () => logWarn(["frontend"], "draft name read failed", { draftId: id }),
        );
    }
    return () => {
      live = false;
    };
    // The key names the drafts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, revision]);
  return names;
}
