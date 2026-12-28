/**
 * DCR-FR-AMLR: while a task's tab is mounted, the new-task cards of its
 * discussion reach its Discuss through this route.
 */
import { useEffect } from "react";

import { registerDiscussRoute } from "../../state/decompositionRoutes";
import { newTaskProposalById } from "../../state/newTaskProposals";
import type { NewTaskProposal } from "../../types";

export function useNewTaskDiscussRoute(
  taskId: string,
  discussNewTask: (proposal: NewTaskProposal) => void,
): void {
  useEffect(
    () =>
      registerDiscussRoute(taskId, (proposalId) => {
        const proposal = newTaskProposalById(proposalId);
        if (proposal) discussNewTask(proposal);
      }),
    [taskId, discussNewTask],
  );
}
