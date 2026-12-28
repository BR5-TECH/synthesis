/**
 * CMT-FR-MPKL: a `new_task_proposal` reference outside the discussion stream.
 *
 * It names `Part N of M` and the proposed name, and activating it opens or
 * focuses the original task's tab and shows that proposal's card.
 */
import { useEffect } from "react";

import { showNewTaskCard } from "../state/decompositionRoutes";
import { ensureNewTasksLoaded, newTaskProposalById, useNewTaskStore } from "../state/newTaskProposals";
import type { NewTaskProposalReference } from "../types";
import { Icon } from "./icons";

export function NewTaskReferenceControl({ attachment }: { attachment: NewTaskProposalReference }) {
  useNewTaskStore();
  useEffect(() => ensureNewTasksLoaded(attachment.draftId), [attachment.draftId]);
  const proposal = newTaskProposalById(attachment.proposalId);
  const name = proposal
    ? `Part ${proposal.position} of ${proposal.total} · ${proposal.name}`
    : "Proposed change";
  return (
    <button
      type="button"
      className="comment-attach__proposal"
      data-testid="comment-attachment-new-task"
      title={`${name} — show it in the change`}
      onClick={() => showNewTaskCard(attachment.draftId, attachment.proposalId)}
    >
      <Icon.Doc size={11} />
      <span className="comment-attach__chip-name">{name}</span>
    </button>
  );
}
