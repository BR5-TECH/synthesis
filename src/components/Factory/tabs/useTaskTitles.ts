/**
 * The titles of the texts of some plan items (`CRA-task-approval.md`
 * CRA-FR-OHWR, `BTD-batch-decision.md` BTD-FR-LYVK): a task's name, or an
 * OpenSpec change's name. Each is read once for each text.
 */
import { useEffect, useState } from "react";

import * as api from "../../../api";
import { logWarn } from "../../../logging";
import type { FactoryItem } from "../../../types";
import { readTaskText } from "./FeatureTaskDocument";
import { useTasksRevision } from "./useTasksRevision";

export function useTaskTitles(tasks: readonly FactoryItem[]): Map<string, string> {
  const [titles, setTitles] = useState(new Map<string, string>());
  const key = tasks.map((t) => `${t.itemId}=${JSON.stringify(t.taskText)}`).join("|");
  useEffect(() => {
    let live = true;
    for (const task of tasks) {
      const ref = task.taskText;
      if (!ref) continue;
      if (ref.kind === "openspec") {
        setTitles((m) => new Map(m).set(task.itemId, ref.change));
        continue;
      }
      void Promise.resolve()
        .then(() => readTaskText(ref))
        .then(
          (read) => live && setTitles((m) => new Map(m).set(task.itemId, read.title)),
          () => logWarn(["frontend"], "task title read failed", { itemId: task.itemId }),
        );
    }
    return () => {
      live = false;
    };
    // The key names the items and their texts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return titles;
}

/**
 * CRA-FR-RCBB / RMP-FR-NTCR: the names of some tasks, by task id. Each is
 * read again when a task changes (CRA-FR-ZKUH).
 */
export function useTaskNames(taskIds: readonly string[]): Map<string, string> {
  const [names, setNames] = useState(new Map<string, string>());
  const key = taskIds.join("|");
  const revision = useTasksRevision();
  useEffect(() => {
    let live = true;
    for (const id of taskIds) {
      void Promise.resolve()
        .then(() => api.openTask(id))
        .then(
          (record) => live && setNames((m) => new Map(m).set(id, record.name)),
          () => logWarn(["frontend"], "task name read failed", { taskId: id }),
        );
    }
    return () => {
      live = false;
    };
    // The key names the tasks.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, revision]);
  return names;
}
