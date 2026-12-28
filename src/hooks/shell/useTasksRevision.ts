/**
 * DRP-FR-05 / DRS-FR-22: the counter every surface that lists tasks reloads
 * on, and the backend channels that bump it.
 */
import { useCallback, useEffect, useState } from "react";
import { onTaskPublicationChanged, onTasksChanged } from "../../events";

export function useTasksRevision(): {
  tasksRevision: number;
  bumpTasks: () => void;
} {
  /**
   * DRP-FR-05: bumped whenever the task set moves — a task created, renamed,
   * graduated, or restatused from a New Artifact tab. The Tasks panel reloads
   * on it, so the list reflects a change made in the viewport without the author
   * refreshing anything.
   *
   * Bumped from two places: directly by the surfaces of this window, and by the
   * backend's `"tasks changed"` event below (DRS-FR-22). The direct bump is not
   * redundant — it lands in the same commit as the action that caused it, where
   * the event arrives a tick later, and it is what keeps the panel correct if
   * the event is ever dropped.
   */
  const [tasksRevision, setTasksRevision] = useState(0);
  const bumpTasks = useCallback(() => setTasksRevision((n) => n + 1), []);

  // DRP-FR-05 / DRS-FR-22: a task changed anywhere — including in another
  // window, or by a write this session did not make.
  useEffect(() => {
    let stop: (() => void) | null = null;
    let cancelled = false;
    void onTasksChanged(bumpTasks).then((fn) => {
      if (cancelled) fn();
      else stop = fn;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [bumpTasks]);

  // DRP-FR-05 / DRS-FR-PXHW: a publication changes no task status, so it
  // sends no `"tasks changed"`. The row's publication marker rides on
  // `list_tasks`, so a change of a publication store re-lists too.
  useEffect(() => {
    let stop: (() => void) | null = null;
    let cancelled = false;
    void onTaskPublicationChanged(() => bumpTasks()).then((fn) => {
      if (cancelled) fn();
      else stop = fn;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [bumpTasks]);

  return { tasksRevision, bumpTasks };
}
