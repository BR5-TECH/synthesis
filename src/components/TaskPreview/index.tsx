/**
 * The task preview tab (`DCR-task-change-review.md` DCR-FR-HWLA,
 * DCR-FR-RJZP; `TAB-tabs.md` TAB-FR-CIGU).
 *
 * It shows the body of one new-task proposal, read-only, rendered as a New
 * Artifact tab renders its prompt. It creates no task and no file, and it
 * re-reads the body when the proposal is updated.
 */
import { useEffect, useState } from "react";

import * as api from "../../api";
import { logWarn } from "../../logging";
import { newTaskProposalById, useNewTaskStore } from "../../state/newTaskProposals";
import { TaskVersionReading } from "../TaskVersionReading";

export function TaskPreviewView({ proposalId, label }: { proposalId: string; label: string }) {
  useNewTaskStore();
  const proposal = newTaskProposalById(proposalId);
  const revision = proposal?.revision ?? 0;
  const [body, setBody] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  // DCR-FR-RJZP: a `change` update bumps the revision, and the body is read again.
  useEffect(() => {
    let live = true;
    api.loadNewTaskProposalBody(proposalId).then(
      (answer) => {
        if (!live) return;
        setBody(answer.body);
        setFailed(false);
      },
      (error: unknown) => {
        if (!live) return;
        setFailed(true);
        logWarn(["frontend"], "task preview body could not be read", {
          proposalId,
          error: String(error),
        });
      },
    );
    return () => {
      live = false;
    };
  }, [proposalId, revision]);

  const place = proposal ? `Part ${proposal.position} of ${proposal.total}` : null;
  return (
    <div className="task-preview" data-testid="task-preview">
      <div className="task-reading task-preview__strip">
        <span className="task-reading__state">
          Proposed change{place ? ` · ${place}` : ""} · Read-only. Nothing is created until you accept it.
        </span>
      </div>
      {failed ? (
        <p className="task-preview__error" role="alert">
          The proposed change could not be read.
        </p>
      ) : body === null ? (
        <p className="task-preview__loading">Reading the proposed change…</p>
      ) : (
        <TaskVersionReading
          text={body}
          mode="wysiwyg"
          label={`Read-only preview of the proposed change ${label}`}
        />
      )}
    </div>
  );
}
