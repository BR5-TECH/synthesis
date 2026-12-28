/**
 * NAW-FR-MONI / NAW-FR-IDIJ: the decomposition facts in the tab's chrome row,
 * beside the archived marker. Neither tag is a control.
 */
import { taskSummaryOf } from "../../state/decompositionRoutes";
import { sequenceLabel, supersededLabel } from "../../types";
import type { TaskSequence, SupersededMarker } from "../../types";

export function DecompositionTags({
  sequence,
  superseded,
}: {
  sequence: TaskSequence | null;
  superseded: SupersededMarker | null;
}) {
  const original = sequence
    ? (taskSummaryOf(sequence.originalDraftId)?.name ?? sequence.originalName)
    : "";
  return (
    <>
      {sequence && (
        <span
          className="task-workspace__archived t-ui-xs"
          data-testid="task-workspace-sequence"
          title={sequenceLabel(sequence, original)}
          aria-label={sequenceLabel(sequence, original)}
        >
          Part {sequence.position} of {sequence.total}
        </span>
      )}
      {superseded && (
        <span
          className="task-workspace__archived t-ui-xs"
          data-testid="task-workspace-superseded"
          title={supersededLabel(superseded)}
          aria-label={supersededLabel(superseded)}
        >
          Superseded
        </span>
      )}
    </>
  );
}
