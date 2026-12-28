/**
 * NAW-FR-41 / DRS-FR-15: the state an inconsistent task renders. It names the
 * inconsistency, offers no editing surface and no rail, presents no file of the
 * task as the prompt, and states that the task is deleted from the Tasks
 * panel — that being the one thing left to do with it.
 */
import { Icon } from "../icons";

export function InconsistentTask({ name }: { name: string }) {
  return (
    <div className="task-workspace">
      <div className="task-workspace__chrome">
        <span className="task-workspace__name">
          <Icon.Diamond size={12} /> {name}
        </span>
      </div>
      <div className="task-workspace__blocked" role="alert">
        <h2 className="t-ui-sm">This change cannot be opened.</h2>
        <p className="t-ui-xs">
          A change is one Markdown prompt, and this one’s storage holds
          something else. Nothing in it has been changed, and no file of it has
          been chosen as the prompt.
        </p>
        <p className="t-ui-xs">
          Delete it from the Changes panel, which is the one thing left to do
          with it.
        </p>
      </div>
    </div>
  );
}
