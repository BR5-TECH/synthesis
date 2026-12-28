/**
 * The shell's half of the decomposition surfaces (`DCR-task-change-review.md`
 * DCR-FR-QQLE, DCR-FR-HWLA, DCR-FR-RJZP; `DRP-tasks-panel.md` DRP-FR-TCRW;
 * `CMT-comments.md` CMT-FR-MPKL).
 *
 * It subscribes to `"new task proposals changed"` once, at the shell, and it
 * wires the routes that open a task's tab and the task preview tab.
 */
import { useEffect, type MutableRefObject } from "react";

import { onNewTaskProposalsChanged } from "../events";
import { closeTaskPreview, configureDecompositionRoutes } from "../state/decompositionRoutes";
import { noteNewTaskChanged } from "../state/newTaskProposals";
import type { Raise } from "../state/notifications";
import { newTaskProposalRaise, type OpenRoot } from "../state/proposalRaises";
import type { TaskSummary } from "../types";
import type { useShellSession } from "./useShellSession";

export function useDecompositionShell(
  s: ReturnType<typeof useShellSession>,
  knownTasks: TaskSummary[],
  rootRef: MutableRefObject<OpenRoot>,
  /** NTF-FR-24: the raise is made by `useAppNotifications` alone. */
  raise: (raise: Raise) => void,
): void {
  // DCR-FR-QQLE / DRP-FR-TCRW: the store follows the event, the Tasks panel
  // re-lists, and a recording or an update that leaves the proposal pending
  // raises. Subscribed once, so no event is lost to a re-subscription.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void onNewTaskProposalsChanged((payload) => {
      noteNewTaskChanged(payload);
      // DCR-FR-RJZP / TAB-FR-OMWY: the preview closes with its proposal.
      if (payload.proposal && payload.proposal.state !== "pending") {
        closeTaskPreview(payload.proposal.id);
      }
      s.bumpTasks();
      const next = newTaskProposalRaise(payload, rootRef.current);
      if (next !== null) raise(next);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // DCR-FR-HWLA / CMT-FR-MPKL: the routes the cards and controls take.
  useEffect(() => {
    configureDecompositionRoutes({
      openTask: (taskId) => {
        const task = knownTasks.find((d) => d.id === taskId);
        if (task) s.openTask({ id: task.id, name: task.name });
        // GRU-FR-WKJD: a task that was just made is not in the list yet, so
        // its record is read. A task that is gone says so.
        else void s.openTaskById(taskId);
      },
      taskOf: (taskId) => knownTasks.find((d) => d.id === taskId),
      openPreview: s.openTaskPreview,
      closePreview: s.closeTaskPreview,
    });
    return () => configureDecompositionRoutes(null);
  }, [knownTasks, s]);
}
